//! Lo que Folio añade a la edición de textos: control de cambios, comentarios en el margen,
//! notas, encabezados en su sitio, índice, enlaces, párrafo, caracteres especiales,
//! marcadores, opciones de búsqueda y recuento de palabras.
use super::*;
use crate::vista_word::mas::{GloboVisto, ANCHO_GLOBOS};
use documento::edicion::{CampoNuevo, DatosParrafo, FormatoP};
use documento::Alin;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Mas {
    Nada,
    MenuRevisar,
    MenuCampos,
    MenuColumnas,
    Registrar,
    VerCambios,
    /// El cambio del cursor: aceptar o rechazar.
    Decidir(bool),
    DecidirTodos(bool),
    SiguienteCambio(i8),
    Comentar,
    Responder(usize),
    EditarComentario(usize),
    Resolver(usize),
    BorrarComentario(usize),
    /// Pulsado un comentario del margen.
    Globo(usize),
    /// Al pie (`false`) o al final.
    Nota(bool),
    Campo(u8),
    PrimeraDistinta,
    Indice,
    Enlace,
    QuitarEnlace,
    Parrafo,
    Especiales,
    Caracter(u16),
    SaltoColumna,
    SaltoSeccion,
    Columnas(u8),
    Marcadores,
    IrMarcador(u16),
    /// Referencia a un marcador: su texto o su página.
    Referencia(u16, bool),
    /// Opciones de búsqueda: mayúsculas (0) o palabra completa (1).
    Buscar(u8),
    Alinear(u8),
    Marca(u8),
    Aceptar,
    Cerrar,
    SalirZona,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Que {
    Comentario,
    Responder(usize),
    EditarComentario(usize),
    Enlace,
    Parrafo,
    Especiales,
    Marcadores,
}

pub(super) struct Dialogo {
    pestana: u64,
    que: Que,
    campos: Vec<(&'static str, Campo)>,
    marcas: Vec<(&'static str, bool)>,
    alin: u8,
    foco: usize,
    /// Lo que no se enseña pero hay que conservar.
    fondo: Option<u32>,
    marcadores: Vec<String>,
}

#[derive(Default)]
pub(super) struct Folio {
    pub dialogo: Option<Dialogo>,
    /// HTML del portapapeles para el pegado que viene.
    pub html: Option<String>,
    /// Ctrl estaba pulsado al hacer clic.
    pub ctrl: bool,
    /// Lo último copiado de un documento, en HTML.
    pub copiado: Option<String>,
}

/// Caracteres especiales habituales con su nombre, para buscarlos.
pub(super) const ESPECIALES: &[(char, &str)] = &[
    ('á', "a aguda"), ('é', "e aguda"), ('í', "i aguda"), ('ó', "o aguda"), ('ú', "u aguda"), ('ü', "u diéresis"), ('ñ', "eñe"),
    ('Á', "A aguda mayúscula"), ('É', "E aguda mayúscula"), ('Í', "I aguda mayúscula"), ('Ó', "O aguda mayúscula"), ('Ú', "U aguda mayúscula"), ('Ü', "U diéresis mayúscula"), ('Ñ', "Eñe mayúscula"),
    ('à', "a grave"), ('è', "e grave"), ('ò', "o grave"), ('ç', "ce cedilla"), ('Ç', "Ce cedilla mayúscula"), ('ï', "i diéresis"), ('l', "ele"),
    ('·', "punto volado ele geminada"), ('¿', "abrir interrogación"), ('¡', "abrir exclamación"), ('«', "comillas angulares abrir"), ('»', "comillas angulares cerrar"), ('“', "comillas inglesas abrir"), ('”', "comillas inglesas cerrar"),
    ('‘', "comilla simple abrir"), ('’', "comilla simple cerrar apóstrofo"), ('—', "raya guion largo"), ('–', "semirraya guion medio"), ('…', "puntos suspensivos"), ('•', "viñeta punto"), ('§', "párrafo sección"),
    ('¶', "calderón marca de párrafo"), ('†', "cruz obelisco"), ('‡', "doble cruz"), ('ª', "ordinal femenino"), ('º', "ordinal masculino"), ('°', "grado"), ('′', "prima minuto"),
    ('″', "doble prima segundo"), ('€', "euro"), ('$', "dólar"), ('£', "libra"), ('¥', "yen"), ('¢', "centavo"), ('©', "copyright derechos de autor"),
    ('®', "marca registrada"), ('™', "marca comercial"), ('%', "por ciento"), ('‰', "por mil"), ('±', "más menos"), ('×', "por multiplicación"), ('÷', "dividido división"),
    ('≈', "aproximadamente igual"), ('≠', "distinto no igual"), ('≤', "menor o igual"), ('≥', "mayor o igual"), ('∞', "infinito"), ('√', "raíz cuadrada"), ('∑', "sumatorio"),
    ('∫', "integral"), ('∂', "derivada parcial"), ('∆', "incremento delta"), ('π', "pi"), ('µ', "micro"), ('Ω', "omega ohmio"), ('α', "alfa"),
    ('β', "beta"), ('γ', "gamma"), ('δ', "delta"), ('λ', "lambda"), ('σ', "sigma"), ('θ', "theta"), ('φ', "fi"),
    ('½', "un medio"), ('¼', "un cuarto"), ('¾', "tres cuartos"), ('¹', "superíndice uno"), ('²', "superíndice dos al cuadrado"), ('³', "superíndice tres al cubo"), ('ⁿ', "superíndice ene"),
    ('←', "flecha izquierda"), ('→', "flecha derecha"), ('↑', "flecha arriba"), ('↓', "flecha abajo"), ('↔', "flecha doble"), ('⇒', "implica flecha doble derecha"), ('⇔', "equivale si y solo si"),
    ('✓', "marca de verificación visto"), ('✗', "aspa cruz"), ('★', "estrella"), ('☆', "estrella vacía"), ('♥', "corazón"), ('☐', "casilla vacía"), ('☑', "casilla marcada"),
    ('■', "cuadrado negro"), ('□', "cuadrado blanco"), ('●', "círculo negro"), ('○', "círculo blanco"), ('◆', "rombo"), ('▶', "triángulo derecha"), ('♪', "nota musical"),
    ('\u{a0}', "espacio de no separación duro"), ('\u{2011}', "guion de no separación"), ('\u{ad}', "guion opcional"), ('\u{2009}', "espacio fino"), ('\u{200b}', "espacio de ancho cero"), ('@', "arroba"), ('#', "almohadilla"),
];

/// Las letras que coinciden con lo buscado.
fn especiales(busca: &str) -> Vec<u16> {
    let b = busca.trim().to_lowercase();
    (0..ESPECIALES.len() as u16)
        .filter(|i| {
            let (c, n) = ESPECIALES[*i as usize];
            b.is_empty() || n.contains(&b) || c.to_string() == b
        })
        .collect()
}
fn cm(pt: f32) -> String {
    let v = (pt / 28.3465 * 100.).round() / 100.;
    format!("{v}").replace('.', ",")
}
fn numero(s: &str) -> Option<f32> {
    s.trim().trim_end_matches(|c: char| c.is_alphabetic() || c == ' ').replace(',', ".").parse::<f32>().ok().filter(|x| x.is_finite())
}
/// La fecha de un comentario, en corto.
fn fecha_corta(f: &str) -> String {
    let d = f.get(..10).unwrap_or("");
    let v: Vec<&str> = d.split('-').collect();
    match v[..] {
        [a, m, d] if a.len() == 4 => format!("{d}/{m}/{a}"),
        _ => String::new(),
    }
}

impl App {
    fn vista_texto(&mut self) -> Option<&mut VistaWord> {
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Word(v)) if v.laminas.is_none() => Some(v),
            _ => None,
        }
    }
    fn es_folio(&self) -> bool {
        matches!(self.vista(), Some(Vista::Word(v)) if v.laminas.is_none())
    }
    /// Comentario del cursor.
    fn comentario_actual(&self) -> Option<usize> {
        let Some(Vista::Word(v)) = self.vista() else { return None };
        let s = v.seleccion_actual()?;
        v.editor()?.comentario_en(s.1)
    }

    pub(super) fn hacer_folio(&mut self, m: Mas) -> Option<Orden2> {
        if !self.es_folio() {
            return None;
        }
        match m {
            Mas::Nada => {}
            Mas::MenuRevisar | Mas::MenuCampos | Mas::MenuColumnas => self.desplegar_folio(m),
            Mas::Registrar => {
                self.en_word(|v, _| {
                    let e = v.editor_mut().ok_or("sin editor")?;
                    e.doc.registrar = !e.doc.registrar;
                    Ok(())
                });
                let si = matches!(self.vista(), Some(Vista::Word(v)) if v.editor().is_some_and(|e| e.doc.registrar));
                self.anotar(if si { "Se registran los cambios" } else { "Ya no se registran los cambios" });
            }
            Mas::VerCambios => {
                self.en_word(|v, f| {
                    let e = v.editor_mut().ok_or("sin editor")?;
                    e.doc.ver_cambios = !e.doc.ver_cambios;
                    v.recomponer(f);
                    Ok(())
                });
            }
            Mas::Decidir(si) => self.editar_word(|e, s| e.decidir(s, si)),
            Mas::DecidirTodos(si) => self.editar_word(|e, s| e.decidir_todos(s, si)),
            Mas::SiguienteCambio(d) => {
                let hay = self.en_word(|v, _| {
                    let s = v.seleccion_actual().ok_or("Pon el cursor en el texto del documento")?;
                    let n = v.editor().and_then(|e| e.siguiente_cambio(s.1, d as i32));
                    if let Some(n) = n {
                        v.ir_a_sitio(n);
                    }
                    Ok(n.is_some())
                });
                if hay == Some(false) {
                    self.anotar("No hay cambios registrados");
                }
            }
            Mas::Comentar => self.abrir_dialogo_folio(Que::Comentario),
            Mas::Responder(i) => self.abrir_dialogo_folio(Que::Responder(i)),
            Mas::EditarComentario(i) => self.abrir_dialogo_folio(Que::EditarComentario(i)),
            Mas::Resolver(i) => {
                let hecho = matches!(self.vista(), Some(Vista::Word(v)) if v.editor().and_then(|e| e.doc.comentarios.get(i)).is_some_and(|c| c.resuelto));
                self.editar_word(|e, s| e.resolver_comentario(s, i, !hecho));
            }
            Mas::BorrarComentario(i) => self.editar_word(|e, s| e.borrar_comentario(s, i)),
            Mas::Globo(i) => {
                if let Err(e) = self.preparar_word() {
                    self.anotar(e);
                    return None;
                }
                let resuelto = matches!(self.vista(), Some(Vista::Word(v)) if v.editor().and_then(|e| e.doc.comentarios.get(i)).is_some_and(|c| c.resuelto));
                let (x, y) = self.raton;
                self.abrir_menu(
                    x,
                    y,
                    vec![op("Responder…", "", Accion::Folio(Mas::Responder(i))), op("Editar…", "", Accion::Folio(Mas::EditarComentario(i))), op(if resuelto { "Reabrir" } else { "Resolver" }, "", Accion::Folio(Mas::Resolver(i))), raya(), op("Eliminar", "", Accion::Folio(Mas::BorrarComentario(i)))],
                );
            }
            Mas::Nota(fin) => self.editar_word(|e, s| e.insertar_nota(s, fin)),
            Mas::Campo(c) => {
                let (pag, total) = match self.vista() {
                    Some(Vista::Word(v)) => (v.pagina_del_cursor(), v.paginas.len()),
                    _ => (1, 1),
                };
                let c = [CampoNuevo::Pagina, CampoNuevo::Paginas, CampoNuevo::Fecha][c as usize % 3];
                self.editar_word(|e, s| e.insertar_campo(s, c, pag, total));
            }
            Mas::PrimeraDistinta => {
                let si = matches!(self.vista(), Some(Vista::Word(v)) if v.seccion().is_some_and(|s| s.primera_distinta));
                self.editar_word(|e, s| e.primera_distinta(s, !si));
            }
            Mas::Indice => self.indice(),
            Mas::Enlace => self.abrir_dialogo_folio(Que::Enlace),
            Mas::QuitarEnlace => self.editar_word(|e, s| e.quitar_enlace(s)),
            Mas::Parrafo => self.abrir_dialogo_folio(Que::Parrafo),
            Mas::Especiales => self.abrir_dialogo_folio(Que::Especiales),
            Mas::Caracter(i) => {
                if let Some((c, _)) = ESPECIALES.get(i as usize) {
                    let s = c.to_string();
                    self.en_word(|v, f| v.escribir(f, &s));
                }
            }
            Mas::SaltoColumna => self.editar_word(|e, s| e.salto_columna(s)),
            Mas::SaltoSeccion => self.editar_word(|e, s| e.salto_seccion(s)),
            Mas::Columnas(n) => self.editar_word(|e, s| e.columnas(s, n)),
            Mas::Marcadores => self.abrir_dialogo_folio(Que::Marcadores),
            Mas::IrMarcador(i) => {
                let Some(n) = self.folio.dialogo.as_ref().and_then(|d| d.marcadores.get(i as usize).cloned()) else { return None };
                self.folio.dialogo = None;
                self.ir_a_marcador(&n);
            }
            Mas::Referencia(i, pagina) => {
                let Some(n) = self.folio.dialogo.as_ref().and_then(|d| d.marcadores.get(i as usize).cloned()) else { return None };
                self.folio.dialogo = None;
                let pag = if pagina {
                    let Some(Vista::Word(v)) = self.vista() else { return None };
                    let p = v.editor().and_then(|e| e.ir_a_marcador(&n)).map(|s| s.p);
                    Some(p.and_then(|p| v.paginas_de_parrafos().get(&p).copied()).unwrap_or(1))
                } else {
                    None
                };
                self.editar_word(|e, s| e.insertar_referencia(s, &n, pag));
            }
            Mas::Buscar(i) => {
                if let Some(v) = self.vista_texto() {
                    if i == 0 {
                        v.busqueda.mayusculas = !v.busqueda.mayusculas;
                    } else {
                        v.busqueda.palabra = !v.busqueda.palabra;
                    }
                }
                self.rebuscar();
            }
            Mas::Alinear(i) => {
                if let Some(d) = &mut self.folio.dialogo {
                    d.alin = i;
                }
            }
            Mas::Marca(i) => {
                if let Some(m) = self.folio.dialogo.as_mut().and_then(|d| d.marcas.get_mut(i as usize)) {
                    m.1 = !m.1;
                }
            }
            Mas::Aceptar => self.aceptar_dialogo_folio(),
            Mas::Cerrar => {
                self.folio.dialogo = None;
                self.foco = None;
            }
            Mas::SalirZona => {
                if let Some(v) = self.vista_texto() {
                    v.salir_de_zona();
                }
            }
        }
        None
    }
    pub(super) fn ir_a_marcador(&mut self, nombre: &str) {
        let r = self.en_word(|v, _| {
            let s = v.editor().and_then(|e| e.ir_a_marcador(nombre)).ok_or("Ese marcador no está en el documento")?;
            v.ir_a_sitio((s, s));
            Ok(())
        });
        let _ = r;
    }

    // ---------- Menús ----------

    pub(super) fn desplegar_folio(&mut self, m: Mas) {
        let a = Accion::Folio(m);
        let sigue = m != Mas::MenuRevisar;
        let Some(c) = self.zonas.iter().find(|z| z.1 == a).map(|z| z.0).or(sigue.then_some([0.; 4])) else { return };
        let (x, y) = if sigue { self.pos_menu } else { (c[0], c[1] + c[3] + 1.) };
        self.pos_menu = (x, y);
        if let Err(e) = self.preparar_word() {
            return self.anotar(e);
        }
        let f = |m: Mas| Accion::Folio(m);
        let v = match m {
            Mas::MenuRevisar => {
                let Some(Vista::Word(w)) = self.vista() else { return };
                let (registra, ver) = w.editor().map_or((false, true), |e| (e.doc.registrar, e.doc.ver_cambios));
                let marca = |si: bool, s: &str| format!("{}{s}", if si { "✓ " } else { "     " });
                let mut v = vec![
                    op(marca(registra, "Registrar cambios"), "Ctrl+Mayús+C", f(Mas::Registrar)),
                    op(marca(ver, "Ver los cambios"), "", f(Mas::VerCambios)),
                    raya(),
                    op("Aceptar este cambio", "", f(Mas::Decidir(true))),
                    op("Rechazar este cambio", "", f(Mas::Decidir(false))),
                    op("Siguiente cambio", "", f(Mas::SiguienteCambio(1))),
                    op("Cambio anterior", "", f(Mas::SiguienteCambio(-1))),
                    op("Aceptar todos", "", f(Mas::DecidirTodos(true))),
                    op("Rechazar todos", "", f(Mas::DecidirTodos(false))),
                    raya(),
                    op("Nuevo comentario…", "Ctrl+Alt+C", f(Mas::Comentar)),
                ];
                if let Some(i) = self.comentario_actual() {
                    v.extend([op("Responder al comentario…", "", f(Mas::Responder(i))), op("Editar el comentario…", "", f(Mas::EditarComentario(i))), op("Resolver o reabrir", "", f(Mas::Resolver(i))), op("Eliminar el comentario", "", f(Mas::BorrarComentario(i)))]);
                }
                v
            }
            Mas::MenuCampos => {
                let primera = matches!(self.vista(), Some(Vista::Word(v)) if v.seccion().is_some_and(|s| s.primera_distinta));
                let pares = matches!(self.vista(), Some(Vista::Word(v)) if v.documento().is_some_and(|d| d.pares_impares));
                vec![
                    op("Número de página", "", f(Mas::Campo(0))),
                    op("Total de páginas", "", f(Mas::Campo(1))),
                    op("Fecha", "", f(Mas::Campo(2))),
                    op("Página X de Y", "", Accion::Maq(super::maqueta::Am::PaginaDe)),
                    raya(),
                    op(format!("{}{}", if primera { "✓ " } else { "     " }, crate::idioma::tr("Primera página distinta")), "", f(Mas::PrimeraDistinta)),
                    op(format!("{}{}", if pares { "✓ " } else { "     " }, crate::idioma::tr("Pares e impares distintos")), "", Accion::Maq(super::maqueta::Am::ParesImpares)),
                ]
            }
            Mas::MenuColumnas => (1..=3).map(|n| op(if n == 1 { "Una columna".to_string() } else { trf!("{} columnas", n) }, "", f(Mas::Columnas(n)))).collect(),
            _ => return,
        };
        self.abrir_menu(x, y, v);
    }
    /// Lo que Folio añade al menú Insertar.
    pub(super) fn insertar_folio(&self) -> Vec<barra::Opcion> {
        if !self.es_folio() {
            return vec![];
        }
        let f = |m: Mas| Accion::Folio(m);
        vec![
            op("Salto de columna", "Ctrl+Mayús+Intro", f(Mas::SaltoColumna)),
            op("Salto de sección", "", f(Mas::SaltoSeccion)),
            op("Columnas…", "", f(Mas::MenuColumnas)),
            raya(),
            op("Comentario…", "Ctrl+Alt+C", f(Mas::Comentar)),
            op("Nota al pie", "Ctrl+Alt+F", f(Mas::Nota(false))),
            op("Nota al final", "Ctrl+Alt+D", f(Mas::Nota(true))),
            op("Hipervínculo…", "", f(Mas::Enlace)),
            op("Marcador y referencia…", "", f(Mas::Marcadores)),
            op("Índice", "", f(Mas::Indice)),
            op("Leyenda…", "", Accion::Maq(super::maqueta::Am::Leyenda)),
            op("Índice de ilustraciones…", "", Accion::Maq(super::maqueta::Am::IndiceIlustraciones)),
            op("Caracteres especiales…", "", f(Mas::Especiales)),
            op("Campos y primera página…", "", f(Mas::MenuCampos)),
            raya(),
            op("Párrafo…", "", f(Mas::Parrafo)),
            op("Tabulaciones…", "", Accion::Maq(super::maqueta::Am::Tabulaciones)),
        ]
    }
    /// Lo que Folio añade al menú del botón derecho.
    pub(super) fn contexto_folio(&self) -> Vec<barra::Opcion> {
        let Some(Vista::Word(v)) = self.vista() else { return vec![] };
        let Some(s) = v.seleccion_actual() else { return vec![] };
        let Some(e) = v.editor() else { return vec![] };
        let f = |m: Mas| Accion::Folio(m);
        let mut o = vec![raya()];
        let enlace = e.enlace_en(s.1).is_some();
        o.push(op(if enlace { "Editar hipervínculo…" } else { "Hipervínculo…" }, "", f(Mas::Enlace)));
        if enlace {
            o.push(op("Quitar hipervínculo", "", f(Mas::QuitarEnlace)));
        }
        match e.comentario_en(s.1) {
            Some(i) => o.extend([op("Responder al comentario…", "", f(Mas::Responder(i))), op("Eliminar el comentario", "", f(Mas::BorrarComentario(i)))]),
            None => o.push(op("Comentario…", "Ctrl+Alt+C", f(Mas::Comentar))),
        }
        if e.cambio_en(s.1) {
            o.extend([op("Aceptar el cambio", "", f(Mas::Decidir(true))), op("Rechazar el cambio", "", f(Mas::Decidir(false)))]);
        }
        o.push(op("Párrafo…", "", f(Mas::Parrafo)));
        o.push(op("Tabulaciones…", "", Accion::Maq(super::maqueta::Am::Tabulaciones)));
        o.extend(super::maqueta::parrafo_mas::opciones_lista(e, s));
        o
    }
    /// Atajos propios. Devuelve si la tecla era suya.
    pub(super) fn tecla_folio(&mut self, k: Tecla, m: Mods) -> Option<Mas> {
        if !m.ctrl || !self.es_folio() {
            return None;
        }
        Some(match k {
            Tecla::Letra('c') if m.mayus && !m.alt => Mas::Registrar,
            Tecla::Letra('c') if m.alt => Mas::Comentar,
            Tecla::Letra('f') if m.alt => Mas::Nota(false),
            Tecla::Letra('d') if m.alt => Mas::Nota(true),
            Tecla::Intro if m.mayus => Mas::SaltoColumna,
            _ => return None,
        })
    }

    // ---------- Índice ----------

    fn indice(&mut self) {
        self.en_word(|v, f| {
            let mapa = v.paginas_de_parrafos();
            v.editar(f, |e, s| e.insertar_indice(s, &|p| mapa.get(&p).copied()))?;
            // Con el índice puesto las páginas se mueven: se actualiza con las de ahora.
            let mapa = v.paginas_de_parrafos();
            let antes = v.editor().map(|e| e.contador_pasos());
            v.editar(f, |e, s| e.insertar_indice(s, &|p| mapa.get(&p).copied()))?;
            if let Some(e) = v.editor_mut().filter(|e| Some(e.contador_pasos()) != antes) {
                e.juntar_pasos();
            }
            Ok(())
        });
    }

    // ---------- Diálogos ----------

    fn abrir_dialogo_folio(&mut self, que: Que) {
        if let Err(e) = self.preparar_word() {
            return self.anotar(e);
        }
        let Some(id) = self.pestanas.get(self.actual).map(|p| p.id) else { return };
        let Some(Vista::Word(v)) = self.vista() else { return };
        let Some(e) = v.editor() else { return };
        let s = v.seleccion_actual();
        if s.is_none() && !matches!(que, Que::Especiales | Que::Marcadores) {
            return self.anotar("Pon el cursor en el texto del documento");
        }
        let mut d = Dialogo { pestana: id, que, campos: vec![], marcas: vec![], alin: 0, foco: 0, fondo: None, marcadores: vec![] };
        match que {
            Que::Comentario | Que::Responder(_) => d.campos.push(("", Campo::default())),
            Que::EditarComentario(i) => {
                let t = e.doc.comentarios.get(i).map_or(String::new(), |c| c.texto.clone());
                let mut c = Campo::nuevo(&t);
                c.todo();
                d.campos.push(("", c));
            }
            Que::Enlace => {
                let destino = s.and_then(|s| e.enlace_en(s.1)).unwrap_or_default();
                let texto: String = v.copiar().chars().filter(|c| !c.is_control()).take(1000).collect();
                let mut c = Campo::nuevo(&destino);
                c.todo();
                d.campos = vec![("Texto", Campo::nuevo(&texto)), ("Dirección", c)];
                d.foco = 1;
            }
            Que::Parrafo => {
                let Some(p) = s.and_then(|s| e.parrafo(s.1.p)) else { return };
                let x = DatosParrafo::de(&p.prop);
                let c = |t: String| Campo::nuevo(&t);
                d.campos = vec![
                    ("Sangría izquierda (cm)", c(cm(x.izq))),
                    ("Sangría derecha (cm)", c(cm(x.der))),
                    ("Primera línea (cm)", c(cm(x.primera))),
                    ("Espacio antes (pt)", c(format!("{}", x.antes.round()))),
                    ("Espacio después (pt)", c(format!("{}", x.despues.round()))),
                    ("Interlineado (veces, pt o mín pt)", c(super::maqueta::parrafo_mas::texto_interlinea(x.interlinea))),
                ];
                d.alin = match x.alin {
                    Alin::Centro => 1,
                    Alin::Derecha => 2,
                    Alin::Justificado => 3,
                    _ => 0,
                };
                d.marcas = vec![
                    ("Mantener con el siguiente", x.con_siguiente),
                    ("Control de viudas y huérfanas", x.viudas),
                    ("Borde alrededor", x.borde),
                    ("Sombreado", x.fondo.is_some()),
                    ("No dividir el párrafo", x.juntas),
                    ("Salto de página antes", x.salto_antes),
                ];
                d.fondo = x.fondo;
            }
            Que::Especiales => d.campos.push(("Buscar", Campo::default())),
            Que::Marcadores => {
                d.marcadores = e.marcadores().into_iter().map(|m| m.0).take(200).collect();
                d.campos.push(("Nombre", Campo::default()));
            }
        }
        if let Some(c) = d.campos.get_mut(d.foco) {
            c.1.poner(c.1.texto.len(), true);
        }
        let foco = d.foco as u8;
        self.folio.dialogo = Some(d);
        self.menu = None;
        self.foco = Some(Cual::Folio(foco));
    }
    pub(super) fn campo_folio(&mut self, i: u8) -> Option<&mut Campo> {
        self.folio.dialogo.as_mut()?.campos.get_mut(i as usize).map(|c| &mut c.1)
    }
    pub(super) fn enfocar_folio(&mut self, c: Cual) {
        if let (Cual::Folio(i), Some(d)) = (c, &mut self.folio.dialogo) {
            d.foco = i as usize;
            self.foco = Some(c);
        }
    }
    fn aceptar_dialogo_folio(&mut self) {
        let Some(d) = self.folio.dialogo.take() else { return };
        self.foco = None;
        if self.pestanas.get(self.actual).is_none_or(|p| p.id != d.pestana) {
            return;
        }
        let texto = |i: usize| d.campos.get(i).map_or(String::new(), |c| c.1.texto.clone());
        match d.que {
            Que::Comentario => {
                let t = texto(0);
                if !t.trim().is_empty() {
                    self.editar_word(|e, s| e.comentar(s, t.trim()));
                }
            }
            Que::Responder(i) => {
                let t = texto(0);
                if !t.trim().is_empty() {
                    self.editar_word(|e, s| e.responder(s, i, t.trim()));
                }
            }
            Que::EditarComentario(i) => {
                let t = texto(0);
                self.editar_word(|e, s| e.cambiar_comentario(s, i, t.trim()));
            }
            Que::Enlace => {
                let (t, a) = (texto(0), texto(1));
                if a.trim().is_empty() {
                    self.editar_word(|e, s| e.quitar_enlace(s));
                } else {
                    self.editar_word(|e, s| e.poner_enlace(s, a.trim(), &t));
                }
            }
            Que::Parrafo => {
                let n = |i: usize| numero(&texto(i));
                let k = 28.3465;
                let (Some(izq), Some(der), Some(pri), Some(antes), Some(desp), Some(int)) = (n(0), n(1), n(2), n(3), n(4), super::maqueta::parrafo_mas::leer_interlinea(&texto(5))) else {
                    self.folio.dialogo = Some(d);
                    self.foco = Some(Cual::Folio(0));
                    return self.anotar("Revisa los números del párrafo");
                };
                let m = |i: usize| d.marcas.get(i).is_some_and(|m| m.1);
                let x = DatosParrafo {
                    izq: (izq * k).clamp(-500., 1500.),
                    der: (der * k).clamp(-500., 1500.),
                    primera: (pri * k).clamp(-1000., 1000.),
                    antes: antes.clamp(0., 1500.),
                    despues: desp.clamp(0., 1500.),
                    interlinea: int,
                    alin: [Alin::Izquierda, Alin::Centro, Alin::Derecha, Alin::Justificado][d.alin as usize % 4],
                    con_siguiente: m(0),
                    viudas: m(1),
                    borde: m(2),
                    fondo: m(3).then(|| d.fondo.unwrap_or(0xE7E6E6)),
                    juntas: m(4),
                    salto_antes: m(5),
                };
                self.editar_word(|e, s| e.parrafos_con(s, &FormatoP::Datos(x)));
            }
            Que::Especiales => {}
            Que::Marcadores => {
                let n = texto(0);
                if !n.trim().is_empty() {
                    self.editar_word(|e, s| e.poner_marcador(s, n.trim()));
                }
            }
        }
    }
    pub(super) fn tecla_dialogo_folio(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Orden2> {
        let Some(d) = &mut self.folio.dialogo else { return None };
        let varias = matches!(d.que, Que::Comentario | Que::Responder(_) | Que::EditarComentario(_));
        match k {
            Tecla::Esc => {
                self.folio.dialogo = None;
                self.foco = None;
            }
            Tecla::Intro if varias && m.mayus => {
                if let Some(c) = d.campos.get_mut(d.foco) {
                    c.1.insertar("\n");
                }
            }
            Tecla::Intro if d.que == Que::Especiales => {
                let v = especiales(&d.campos[0].1.texto);
                if let Some(i) = v.first() {
                    return self.hacer_folio(Mas::Caracter(*i));
                }
            }
            Tecla::Intro => self.aceptar_dialogo_folio(),
            Tecla::Tab if !d.campos.is_empty() => {
                let n = d.campos.len();
                d.foco = (d.foco + if m.mayus { n - 1 } else { 1 }) % n;
                self.foco = Some(Cual::Folio(d.foco as u8));
            }
            Tecla::Letra('v') if m.ctrl => return Some(Orden2::Pegar),
            Tecla::Letra('c' | 'x') if m.ctrl => {
                let c = d.campos.get_mut(d.foco)?;
                let s = c.1.elegido().to_string();
                if k == Tecla::Letra('x') {
                    c.1.insertar("");
                }
                return (!s.is_empty()).then_some(Orden2::Copiar(s));
            }
            _ => {
                if let Some(c) = d.campos.get_mut(d.foco) {
                    c.1.tecla(k, m, texto);
                }
            }
        }
        None
    }
    /// Pega en el diálogo abierto. Devuelve si lo había.
    pub(super) fn pegar_dialogo_folio(&mut self, s: &str) -> bool {
        let Some(d) = &mut self.folio.dialogo else { return false };
        let varias = matches!(d.que, Que::Comentario | Que::Responder(_) | Que::EditarComentario(_));
        let t: String = if varias { s.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || *c == '\n').take(20_000).collect() } else { s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(2000).collect() };
        if let Some(c) = d.campos.get_mut(d.foco) {
            c.1.insertar(&t);
        }
        true
    }
    pub(super) fn pintar_dialogo_folio(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(d) = &self.folio.dialogo else { return };
        let (que, campos, marcas, alin, foco) = (d.que, d.campos.clone(), d.marcas.clone(), d.alin, d.foco);
        let marcadores = d.marcadores.clone();
        let varias = matches!(que, Que::Comentario | Que::Responder(_) | Que::EditarComentario(_));
        let ancho = match que {
            Que::Especiales => 460f32,
            Que::Parrafo => 520.,
            _ => 440.,
        }
        .min(aw - 8.);
        let titulo = match que {
            Que::Comentario => "Nuevo comentario",
            Que::Responder(_) => "Responder al comentario",
            Que::EditarComentario(_) => "Editar el comentario",
            Que::Enlace => "Hipervínculo",
            Que::Parrafo => "Párrafo",
            Que::Especiales => "Caracteres especiales",
            Que::Marcadores => "Marcadores y referencias",
        };
        let lista = especiales(campos.first().map_or("", |c| c.1.texto.as_str()));
        let por_fila = 12usize;
        let filas_esp = lista.len().div_ceil(por_fila).min(9);
        let alto = 44.
            + campos.len() as f32 * if varias { 110. } else { 34. }
            + if que == Que::Parrafo { 34. } else { 0. }
            + marcas.len() as f32 * 24.
            + if que == Que::Especiales { filas_esp as f32 * 34. + 26. } else { 0. }
            + if que == Que::Marcadores { marcadores.len().min(8) as f32 * 28. + if marcadores.is_empty() { 0. } else { 24. } } else { 0. }
            + 44.;
        let (x, y) = (((aw - ancho) / 2.).max(2.), ((ah - alto) / 3.).max(2.));
        self.zonas.push(([0., 0., aw, ah], Accion::Folio(Mas::Nada)));
        o.push(Orden::Velo { x: x + 2., y: y + 3., w: ancho, h: alto, color: 0, alfa: 0.18 });
        o.push(Orden::Rect { x, y, w: ancho, h: alto, color: t.barra });
        o.extend(dibujo::marco(x, y, ancho, alto, 1., t.linea));
        self.zonas.push(([x, y, ancho, alto], Accion::Folio(Mas::Nada)));
        self.rotulo(o, titulo, x + 12., y + 20., TAM + 1., t.texto, false);
        let mut yy = y + 40.;
        let cara = self.fuentes.buscar("Carlito", false, false);
        let etiqueta = if campos.iter().any(|c| !c.0.is_empty()) { if que == Que::Parrafo { 170. } else { 80. } } else { 0. };
        for (i, (nombre, c)) in campos.iter().enumerate() {
            let h = if varias { 100. } else { 28. };
            if !nombre.is_empty() {
                self.rotulo(o, nombre, x + 12., yy + 14., TAM, t.texto, false);
            }
            let caja = [x + 12. + etiqueta, yy, ancho - 24. - etiqueta, h];
            let cual = Cual::Folio(i as u8);
            o.push(Orden::Rect { x: caja[0], y: caja[1], w: caja[2], h: caja[3], color: t.campo });
            o.extend(dibujo::marco(caja[0], caja[1], caja[2], caja[3], 1., if i == foco { t.acento } else { t.linea }));
            let mut v = vec![];
            let e = self.pintar_campo(&mut v, c, [caja[0] + 6., caja[1] + 3., caja[2] - 12., caja[3] - 6.], &cara, TAM, t.texto, t);
            if i != foco {
                v.remove(v.len() - 2);
            }
            o.extend(v);
            self.escritos.push((cual, e));
            self.zonas.push((caja, Accion::Campo(cual)));
            yy += h + 6.;
        }
        if que == Que::Parrafo {
            self.rotulo(o, "Alineación", x + 12., yy + 14., TAM, t.texto, false);
            let mut bx = x + 12. + etiqueta;
            for (i, s) in ["Izquierda", "Centrada", "Derecha", "Justificada"].iter().enumerate() {
                if alin as usize == i {
                    let w = self.ancho(s, TAM, false) + 20.;
                    o.push(Orden::Rect { x: bx, y: yy, w, h: 28., color: t.encima });
                    o.extend(dibujo::marco(bx, yy, w, 28., 1., t.acento));
                }
                bx += self.boton(o, s, bx, yy, 28., Accion::Folio(Mas::Alinear(i as u8)), t) + 2.;
            }
            yy += 34.;
        }
        for (i, (s, si)) in marcas.iter().enumerate() {
            self.pintar_marca(o, [x + 14., yy + 4., 14., 14.], *si, t);
            self.rotulo(o, s, x + 36., yy + 11., TAM, t.texto, false);
            self.zonas.push(([x + 8., yy, 300., 22.], Accion::Folio(Mas::Marca(i as u8))));
            yy += 24.;
        }
        if que == Que::Especiales {
            let lado = ((ancho - 24.) / por_fila as f32).floor();
            let cara_texto = self.fuentes.buscar("DejaVu Sans", false, false);
            let mut nombre = None;
            for (k, i) in lista.iter().take(por_fila * 9).enumerate() {
                let (c, n) = ESPECIALES[*i as usize];
                let caja = [x + 12. + (k % por_fila) as f32 * lado, yy + (k / por_fila) as f32 * 34., lado - 2., 32.];
                let encima = dentro(caja, self.raton.0, self.raton.1);
                if encima {
                    nombre = Some(n);
                }
                o.push(Orden::Rect { x: caja[0], y: caja[1], w: caja[2], h: caja[3], color: if encima { t.encima } else { t.campo } });
                o.extend(dibujo::marco(caja[0], caja[1], caja[2], caja[3], 1., t.linea));
                let ver = match c {
                    '\u{a0}' => "⍽".to_string(),
                    '\u{2011}' | '\u{ad}' => "-".to_string(),
                    '\u{2009}' | '\u{200b}' => "|".to_string(),
                    c => c.to_string(),
                };
                let forma = self.fuentes.formar(&cara_texto, &ver);
                o.push(Orden::Texto { x: caja[0] + (caja[2] - forma.ancho * 17.) / 2., y: caja[1] + 22., tam: 17., color: t.texto, forma, giro: 0. });
                self.zonas.push((caja, Accion::Folio(Mas::Caracter(*i))));
            }
            yy += filas_esp as f32 * 34.;
            let pista = nombre.map_or_else(|| if lista.is_empty() { "No hay ninguno con ese nombre".to_string() } else { "Pulsa uno para escribirlo".to_string() }, |n| n.to_string());
            self.rotulo(o, &pista, x + 12., yy + 12., 13., t.tenue, false);
            yy += 26.;
        }
        if que == Que::Marcadores && !marcadores.is_empty() {
            self.rotulo(o, "Marcadores del documento", x + 12., yy + 10., 13., t.tenue, false);
            yy += 24.;
            for (i, n) in marcadores.iter().take(8).enumerate() {
                self.recortado_crudo(o, n, x + 12., yy + 13., ancho - 290., TAM, t.texto);
                let mut bx = x + ancho - 272.;
                bx += self.boton(o, "Ir", bx, yy, 26., Accion::Folio(Mas::IrMarcador(i as u16)), t) + 2.;
                bx += self.boton(o, "Su texto", bx, yy, 26., Accion::Folio(Mas::Referencia(i as u16, false)), t) + 2.;
                self.boton(o, "Su página", bx, yy, 26., Accion::Folio(Mas::Referencia(i as u16, true)), t);
                yy += 28.;
            }
        }
        let yb = y + alto - 38.;
        if que == Que::Especiales {
            self.boton(o, "Cerrar", x + 8., yb, 30., Accion::Folio(Mas::Cerrar), t);
            return;
        }
        let si = match que {
            Que::Marcadores => "Añadir marcador",
            Que::Enlace => "Aceptar",
            Que::Responder(_) => "Responder",
            _ => "Aceptar",
        };
        let w = self.boton(o, si, x + 8., yb, 30., Accion::Folio(Mas::Aceptar), t);
        let w2 = self.boton(o, "Cancelar", x + 14. + w, yb, 30., Accion::Folio(Mas::Cerrar), t);
        if varias {
            self.rotulo(o, "Mayús+Intro: otra línea", x + 24. + w + w2, yb + 15., 12., t.tenue, false);
        }
        if que == Que::Enlace {
            self.rotulo(o, "Sin dirección se quita el enlace", x + 24. + w + w2, yb + 15., 12., t.tenue, false);
        }
    }

    // ---------- Comentarios en el margen ----------

    pub(super) fn pintar_globos(&mut self, o: &mut Vec<Orden>, t: &Tema) {
        let Some(Vista::Word(v)) = self.vista() else { return };
        if v.laminas.is_some() {
            return;
        }
        let globos = v.globos();
        if globos.is_empty() {
            return;
        }
        let k = v.zoom_real();
        let area = self.contenido;
        let ancho = (ANCHO_GLOBOS - 12.) * k;
        if ancho < 50. {
            return;
        }
        // Cada comentario una vez, con sus respuestas debajo.
        let mut vistos = std::collections::HashSet::new();
        let principales: Vec<&GloboVisto> = globos.iter().filter(|g| vistos.insert(g.comentario) && g.datos.padre.is_none_or(|p| !globos.iter().any(|x| x.comentario == p))).collect();
        let tam = (11. * k.sqrt()).clamp(10., 14.);
        let paso = tam * 1.35;
        let mut abajo = f32::MIN;
        o.push(Orden::Recorte { x: area[0], y: area[1], w: area[2], h: area[3] });
        for g in principales {
            let respuestas: Vec<&GloboVisto> = {
                let mut ya = std::collections::HashSet::new();
                globos.iter().filter(|x| x.datos.padre == Some(g.comentario) && ya.insert(x.comentario)).collect()
            };
            let w = ancho;
            let mut lineas: Vec<(String, u32, bool)> = vec![];
            let mut poner = |s: &mut Self, c: &documento::Comentario, sangria: bool| {
                let color = maquetacion::color_autor(&c.autor);
                let cab = format!("{}{}  {}", if sangria { "↳ " } else { "" }, c.autor, fecha_corta(&c.fecha));
                lineas.push((cab, color, true));
                for l in s.lineas(&c.texto, w - 16., tam, 6) {
                    lineas.push((l, t.texto, false));
                }
            };
            poner(self, &g.datos, false);
            for r in &respuestas {
                poner(self, &r.datos, true);
            }
            let h = lineas.len() as f32 * paso + 10.;
            let y = (g.y - 4.).max(abajo + 6.);
            abajo = y + h;
            let bx = g.derecha + 8. * k;
            if y > area[1] + area[3] || y + h < area[1] {
                continue;
            }
            let resuelto = g.datos.resuelto;
            let color = maquetacion::color_autor(&g.datos.autor);
            // Línea del texto al comentario.
            let patron = dibujo::Patron::Rayas;
            o.push(Orden::Linea { x0: g.x, y0: g.y + g.alto, x1: g.derecha, y1: g.y + g.alto, grosor: 1., color, patron });
            o.push(Orden::Linea { x0: g.derecha, y0: g.y + g.alto, x1: bx, y1: y + 10., grosor: 1., color, patron });
            let fondo = if self.oscuro { t.barra } else if resuelto { 0xF2F2F2 } else { 0xFFFBE6 };
            o.push(Orden::Velo { x: bx + 1.5, y: y + 2., w, h, color: 0, alfa: 0.12 });
            o.push(Orden::Rect { x: bx, y, w, h, color: fondo });
            o.push(Orden::Rect { x: bx, y, w: 3., h, color });
            o.extend(dibujo::marco(bx, y, w, h, 1., t.linea));
            for (i, (l, c, cab)) in lineas.iter().enumerate() {
                let c = if resuelto { t.tenue } else { *c };
                let cara = self.fuentes.buscar("Carlito", *cab, false);
                let forma = self.fuentes.formar(&cara, l);
                let ly = y + 6. + i as f32 * paso + tam;
                let _ = cara;
                o.push(Orden::Recorte { x: bx + 8., y: y + 2., w: w - 12., h: h - 4. });
                o.push(Orden::Texto { x: bx + 9., y: ly, tam, color: c, forma, giro: 0. });
                o.push(Orden::FinRecorte);
            }
            if resuelto {
                self.rotulo(o, "Resuelto", bx + w - 54., y + 6. + paso / 2., 11., t.tenue, false);
            }
            self.zonas.push(([bx, y, w, h], Accion::Folio(Mas::Globo(g.comentario))));
        }
        o.push(Orden::FinRecorte);
    }

    // ---------- Encabezados y pies en su sitio ----------

    /// Doble clic en el margen de arriba o de abajo: edita el encabezado o el pie, y lo crea si no hay.
    pub(super) fn doble_clic_folio(&mut self, x: f32, y: f32) {
        let Some(Vista::Word(v)) = self.vista() else { return };
        if v.editando_zona() || v.laminas.is_some() {
            return;
        }
        let Some(pie) = v.hueco_de_zona(x, y) else { return };
        let r = self.en_word(|v, f| {
            let s = v.seleccion_actual().ok_or("Pon el cursor en el texto del documento")?;
            let e = v.editor().ok_or("sin editor")?;
            let sec = e.seccion_de(s.1.p);
            let zona = |e: &documento::edicion::Editor| {
                let z = e.doc.secciones.get(sec)?;
                let v = if pie { &z.pies } else { &z.cabeceras };
                let b = v[0].as_ref().or(v[1].as_ref())?;
                let mut id = None;
                documento::parrafos(b, &mut |p| {
                    if id.is_none() && p.id != 0 {
                        id = Some(p.id);
                    }
                });
                id
            };
            if zona(e).is_none() {
                v.editar(f, |e, s| e.poner_zona(s, pie, "", false))?;
            }
            let id = v.editor().and_then(zona).ok_or("no se ha podido crear")?;
            v.entrar_en_zona();
            let s = documento::edicion::Sitio { p: id, i: 0 };
            v.ir_a_sitio((s, s));
            Ok(())
        });
        let _ = r;
    }
    pub(super) fn pintar_zona_folio(&mut self, o: &mut Vec<Orden>, t: &Tema) {
        let Some(Vista::Word(v)) = self.vista() else { return };
        let cajas = v.cajas_de_zona();
        if cajas.is_empty() {
            return;
        }
        let area = self.contenido;
        o.push(Orden::Recorte { x: area[0], y: area[1], w: area[2], h: area[3] });
        for (c, pie) in cajas {
            let [x, y, w, h] = c;
            for (a, b) in [((x, y), (x + w, y)), ((x, y + h), (x + w, y + h))] {
                o.push(Orden::Linea { x0: a.0, y0: a.1, x1: b.0, y1: b.1, grosor: 1., color: t.acento, patron: dibujo::Patron::Rayas });
            }
            let s = if pie { "Pie de página" } else { "Encabezado" };
            let ly = if pie { y - 22. } else { y + h };
            let lw = self.ancho(s, 12., false) + 16.;
            o.push(Orden::Rect { x: x + 8., y: ly, w: lw, h: 22., color: t.acento });
            self.rotulo(o, s, x + 16., ly + 11., 12., 0xFFFFFF, false);
            let bw = self.ancho("Cerrar", 12., false) + 16.;
            o.push(Orden::Rect { x: x + 12. + lw, y: ly, w: bw, h: 22., color: t.barra });
            o.extend(dibujo::marco(x + 12. + lw, ly, bw, 22., 1., t.acento));
            self.rotulo(o, "Cerrar", x + 20. + lw, ly + 11., 12., t.texto, false);
            self.zonas.push(([x + 12. + lw, ly, bw, 22.], Accion::Folio(Mas::SalirZona)));
        }
        o.push(Orden::FinRecorte);
    }

    // ---------- Búsqueda y barra de abajo ----------

    /// Botones de opciones del cuadro de buscar, a la izquierda de `x`. Devuelve lo que ocupan.
    pub(super) fn opciones_busqueda(&mut self, o: &mut Vec<Orden>, x: f32, y: f32, t: &Tema) -> f32 {
        let Some(Vista::Word(v)) = self.vista() else { return 0. };
        if v.laminas.is_some() {
            return 0.;
        }
        let b = v.busqueda;
        let mut bx = x;
        for (i, (s, si, ayuda)) in [("Aa", b.mayusculas, "Distinguir mayúsculas"), ("«ab»", b.palabra, "Solo palabras completas")].into_iter().enumerate() {
            let w = self.ancho(s, 13., false) + 12.;
            let c = [bx, y, w, 26.];
            if si {
                o.push(Orden::Rect { x: c[0], y: c[1], w, h: 26., color: t.encima });
                o.extend(dibujo::marco(c[0], c[1], w, 26., 1., t.acento));
            } else if dentro(c, self.raton.0, self.raton.1) {
                o.push(Orden::Rect { x: c[0], y: c[1], w, h: 26., color: t.encima });
            }
            if dentro(c, self.raton.0, self.raton.1) {
                self.ayuda = Some((ayuda, self.raton.0, self.raton.1));
            }
            self.rotulo(o, s, bx + 6., y + 13., 13., t.texto, false);
            self.zonas.push((c, Accion::Folio(Mas::Buscar(i as u8))));
            bx += w + 2.;
        }
        bx - x
    }
    /// Se va a pegar en un documento con formato: vale la pena leer el HTML del portapapeles.
    pub fn quiere_html(&self) -> bool {
        self.es_folio() && !self.solo_valores && self.folio.dialogo.is_none() && self.busca.is_none() && self.menu.is_none()
    }
    /// Pega con el HTML del portapapeles, si lo hay.
    pub fn pegar_con(&mut self, s: &str, html: Option<String>) {
        self.folio.html = html;
        self.pegar(s);
        self.folio.html = None;
    }
    /// HTML de lo último copiado de un documento.
    pub fn tomar_html(&mut self) -> Option<String> {
        self.folio.copiado.take()
    }
    pub(super) fn copiar_html(&mut self) {
        self.folio.copiado = self.vista_texto().and_then(|v| v.html_de_seleccion());
    }
    /// Palabras y caracteres, para la barra de abajo.
    pub(super) fn recuento_folio(&mut self) -> Option<String> {
        self.vista_texto()?.recuento()
    }
}
