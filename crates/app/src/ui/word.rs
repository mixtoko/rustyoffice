//! Word document editing.
use super::*;
use documento::edicion::{Editor, FormatoC, FormatoP, Recorte, Seleccion};
use documento::Alin;

/// What was copied from a document, with its format.
pub(super) struct Copia {
    pestana: u64,
    texto: String,
    recorte: Recorte,
}
pub(super) const INTERLINEAS: [f32; 5] = [1., 1.15, 1.5, 2., 3.];

pub(super) fn opciones_tabla() -> Vec<barra::Opcion> {
    vec![
        raya(),
        op("Insertar fila debajo", "", Accion::CeldasTabla(false, false)),
        op("Insertar columna a la derecha", "", Accion::CeldasTabla(true, false)),
        op("Eliminar fila", "", Accion::CeldasTabla(false, true)),
        op("Eliminar columna", "", Accion::CeldasTabla(true, true)),
        op("Eliminar tabla", "", Accion::QuitarTabla),
    ]
    .into_iter()
    .chain(App::opciones_tabla_maq())
    .collect()
}

impl App {
    pub fn nuevo_documento(&mut self) {
        let n = (1..).find(|n| !self.pestanas.iter().any(|p| p.titulo == trf!("Documento {}", n))).unwrap_or(1);
        let mut v = VistaWord::nueva(vec![]);
        let e = Editor::de_paquete(crate::plantillas::documento_en_blanco(&crate::ajustes::actuales())).unwrap_or_else(|_| Editor::en_blanco());
        v.poner_editor(e, &mut self.fuentes);
        v.al_principio();
        self.anadir_nueva(trf!("Documento {}", n), Vista::Word(Box::new(v)));
    }
    /// Prepares editing when the cursor is placed. If it cannot, the reason is recorded.
    pub(super) fn preparar_word(&mut self) -> Result<(), String> {
        let p = self.pestanas.get_mut(self.actual).ok_or("no hay nada abierto")?;
        let Vista::Word(v) = &mut p.vista else { return Err("no es un documento".into()) };
        // Edits apply to the real document, not to the mail merge preview.
        v.salir_previa();
        if p.leyendo {
            return Err("Espera a que termine de leerse para editar".into());
        }
        if v.con_editor() {
            return Ok(());
        }
        if let Some(e) = &v.no_editable {
            return Err(e.clone());
        }
        let antes = sello(&p.ruta);
        let b = crate::formatos::leer(&p.ruta).map(|x| x.0);
        if antes.is_none() || antes != p.sello || antes != sello(&p.ruta) {
            self.recargar();
            return Err("El archivo ha cambiado: se vuelve a leer".into());
        }
        // An odd document must not bring the application down.
        let fuentes = &mut self.fuentes;
        let path: std::sync::Arc<str> = p.ruta.to_string_lossy().into();
        let r = b.map_err(|e| e.to_string()).and_then(|b| {
            catch_unwind(AssertUnwindSafe(|| Editor::nuevo(b).map(|mut e| {
                e.doc.field_data.path = Some(path);
                v.poner_editor(e, fuentes)
            }))).unwrap_or_else(|_| Err("tiene algo que RustyOffice no sabe cambiar".into()))
        });
        if let Err(e) = &r {
            v.no_editable = Some(trf!("No se puede editar: {}", e));
        }
        r.map_err(|e| trf!("No se puede editar: {}", e))
    }
    /// Changes the current document and shows the failure, if any.
    pub(super) fn en_word<T>(&mut self, f: impl FnOnce(&mut VistaWord, &mut Fuentes) -> Result<T, String>) -> Option<T> {
        let r = self.preparar_word();
        let p = self.pestanas.get_mut(self.actual)?;
        let Vista::Word(v) = &mut p.vista else { return None };
        let r = r.and_then(|_| f(v, &mut self.fuentes));
        match r {
            Ok(x) => {
                p.nota = None;
                self.rebuscar_aqui();
                Some(x)
            }
            Err(e) => {
                p.nota = Some(e);
                None
            }
        }
    }
    pub(super) fn editar_word(&mut self, op: impl FnOnce(&mut Editor, Seleccion) -> Result<Seleccion, String>) {
        self.en_word(|v, f| v.editar(f, op));
    }
    pub(super) fn orden_word(&mut self, a: Accion) -> Option<Orden2> {
        if matches!(a, Accion::Copiar | Accion::Cortar) {
            let id = self.pestanas.get(self.actual)?.id;
            let Some(Vista::Word(v)) = self.vista() else { return None };
            let s = v.copiar();
            let r = v.recortar();
            if s.is_empty() {
                return None;
            }
            self.copia = r.map(|r| Copia { pestana: id, texto: s.clone(), recorte: r });
            self.copiar_html();
            if a == Accion::Cortar {
                self.editar_word(|e, s| e.borrar(s));
            }
            return Some(Orden2::Copiar(s));
        }
        if a == Accion::Imagen {
            self.preparar_word().map_err(|e| self.anotar(e)).ok()?;
            return Some(Orden2::Imagen(self.pestanas[self.actual].id));
        }
        // Needed to know the state of the selection.
        if let Err(e) = self.preparar_word() {
            self.anotar(e);
            return None;
        }
        let Some(Vista::Word(v)) = self.vista() else { return None };
        let x = v.aspecto();
        let caracter = match a {
            Accion::Negrita => Some(FormatoC::Negrita(!x.negrita)),
            Accion::Cursiva => Some(FormatoC::Cursiva(!x.cursiva)),
            Accion::Subrayado => Some(FormatoC::Subrayado(!x.subrayado)),
            Accion::Tachado => Some(FormatoC::Tachado(!x.tachado)),
            Accion::Tam(d) => Some(FormatoC::Tam(hoja::otro_tam(x.tam, d))),
            Accion::PonerTam(i) => Some(FormatoC::Tam(hoja::TAMANOS[i as usize % hoja::TAMANOS.len()])),
            Accion::Fuente(i) => Some(FormatoC::Fuente(hoja::FUENTES[i as usize % hoja::FUENTES.len()].into())),
            Accion::Color(false, c) => Some(FormatoC::Color(c)),
            Accion::Color(true, c) => Some(FormatoC::Fondo(c)),
            Accion::QuitarFormato => Some(FormatoC::Limpiar),
            _ => None,
        };
        if let Some(c) = caracter {
            self.en_word(|v, f| v.formatear(f, c));
            return None;
        }
        let parrafo = match a {
            Accion::AlinH(i) => Some(FormatoP::Alin([Alin::Izquierda, Alin::Centro, Alin::Derecha, Alin::Justificado][i as usize % 4])),
            Accion::Estilo(i) => v.estilo(i as usize).map(FormatoP::Estilo),
            Accion::ListaTexto(n) => Some(FormatoP::Lista((x.lista != 1 + n as u8).then_some(n))),
            Accion::Sangria(d) => Some(FormatoP::Nivel(d as i32)),
            Accion::Interlinea(i) => Some(FormatoP::Interlineado(INTERLINEAS[i as usize % INTERLINEAS.len()])),
            _ => None,
        };
        if let Some(p) = parrafo {
            let estilo = matches!(p, FormatoP::Estilo(_));
            self.en_word(|v, f| {
                v.editar(f, |e, s| e.parrafos_con(s, &p))?;
                if estilo {
                    v.renovar_estilos();
                }
                Ok(())
            });
            return None;
        }
        match a {
            Accion::Deshacer | Accion::Rehacer => {
                self.en_word(|v, f| {
                    v.deshacer(f, a == Accion::Rehacer);
                    Ok(())
                });
            }
            Accion::Borrar => self.editar_word(|e, s| if s.0 == s.1 { e.borrar_junto(s.1, 1, false) } else { e.borrar(s) }),
            Accion::Pagina(q) => self.editar_word(|e, s| e.pagina(s, q)),
            Accion::SaltoPagina => self.editar_word(|e, s| e.escribir(s, "\u{c}", &[])),
            Accion::Tabla(f, c) => self.editar_word(|e, s| e.insertar_tabla(s, f as usize, c as usize)),
            Accion::CeldasTabla(columna, quita) => self.editar_word(|e, s| e.tabla(s.1, columna, quita)),
            Accion::QuitarTabla => self.editar_word(|e, s| e.quitar_tabla(s.1)),
            _ => {}
        }
        None
    }
    pub(super) fn poner_imagen(&mut self, id: u64, ruta: PathBuf) {
        let Some(i) = self.pestanas.iter().position(|p| p.id == id) else { return };
        self.elegir(i);
        let leida = (|| {
            let m = std::fs::metadata(&ruta).map_err(|e| e.to_string())?;
            if m.len() > 50 << 20 {
                return Err("la imagen es demasiado grande".to_string());
            }
            let b = std::fs::read(&ruta).map_err(|e| e.to_string())?;
            let (w, h, ext) = dibujo::medir_imagen(&b).ok_or("ese archivo no es una imagen PNG, JPEG, GIF o BMP")?;
            Ok((b, w, h, ext))
        })();
        match leida {
            Ok((b, w, h, ext)) => self.editar_word(|e, s| e.insertar_imagen(s, b, ext, w, h)),
            Err(e) => self.anotar(trf!("No se ha insertado: {}", e)),
        }
    }
    pub(super) fn tecla_word(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> bool {
        let Some(Vista::Word(v)) = self.vista() else { return false };
        if v.laminas.is_some() {
            return false;
        }
        // Without a cursor, keys move the page.
        if !v.con_cursor() {
            return false;
        }
        let mueve = matches!(k, Tecla::Izq | Tecla::Der | Tecla::Arr | Tecla::Aba | Tecla::RePag | Tecla::AvPag | Tecla::Inicio | Tecla::Fin);
        if mueve {
            if self.preparar_word().is_err() {
                return false;
            }
            let Some(Vista::Word(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return false };
            return v.mover_cursor(k, m.mayus, m.ctrl);
        }
        let (en_tabla, en_lista, al_inicio) = (v.en_tabla(), v.en_lista(), v.al_inicio());
        match k {
            Tecla::Esc => return false,
            Tecla::Borrar | Tecla::Supr => {
                let d = if k == Tecla::Borrar { -1 } else { 1 };
                self.editar_word(|e, s| if s.0 == s.1 { e.borrar_junto(s.1, d, m.ctrl) } else { e.borrar(s) });
            }
            Tecla::Intro if m.ctrl => self.editar_word(|e, s| e.escribir(s, "\u{c}", &[])),
            Tecla::Intro if m.mayus => self.editar_word(|e, s| e.escribir(s, "\n", &[])),
            Tecla::Intro => {
                if !self.aceptar_completado() {
                    self.autocorregir_word("", true);
                    self.editar_word(|e, s| e.partir(s));
                }
            }
            Tecla::Tab if en_tabla => self.editar_word(|e, s| e.otra_celda(s.1, if m.mayus { -1 } else { 1 })),
            Tecla::Tab if en_lista && al_inicio || m.mayus => self.editar_word(|e, s| e.parrafos_con(s, &FormatoP::Nivel(if m.mayus { -1 } else { 1 }))),
            Tecla::Tab => {
                self.en_word(|v, f| v.escribir(f, "\t"));
            }
            Tecla::Letra(_) if !m.ctrl => {
                let s: String = texto.unwrap_or("").chars().filter(|c| !c.is_control()).collect();
                if s.is_empty() {
                    return false;
                }
                self.en_word(|v, f| v.escribir(f, &s));
                self.autocorregir(&s);
            }
            _ => return false,
        }
        true
    }
    pub(super) fn pegar_word(&mut self, s: &str, valores: bool) {
        let id = self.pestanas.get(self.actual).map(|p| p.id);
        // What is copied right here keeps its format.
        let propia = self.copia.as_ref().filter(|c| !valores && Some(c.pestana) == id && c.texto.trim_end() == s.replace("\r\n", "\n").trim_end()).map(|c| c.recorte.clone());
        let html = self.folio.html.take().filter(|_| !valores && propia.is_none());
        self.editar_word(|e, sel| match (propia, html) {
            (Some(r), _) => e.pegar(sel, &r),
            // With format if possible; otherwise, as text.
            (None, Some(h)) => e.pegar_html(sel, &h).or_else(|_| e.pegar_texto(sel, s)),
            (None, None) => e.pegar_texto(sel, s),
        });
    }
    pub(super) fn reemplazar_word(&mut self, a: &str, todo: bool) {
        let Some(de) = self.busca.as_ref().map(|b| b.texto.clone()) else { return };
        let Some(n) = self.en_word(|v, f| v.reemplazar(f, &de, a, todo)) else { return };
        if todo {
            self.anotar(if n == 1 { "1 cambio".into() } else { trf!("{} cambios", n) });
        } else if let Some(Vista::Word(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            v.siguiente_al_cursor();
        }
    }
}
