//! Lo común a Folio, Ábaco y Proyector: preferencias, recuperación automática y plantillas.
//!
//! Sus diálogos son modales y viven aquí; en el resto de la interfaz solo hay enganches de una línea.
use super::*;
use crate::plantillas::{self, Tipo};

/// Órdenes de los diálogos comunes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Op {
    /// Pulsar dentro del diálogo, fuera de sus botones: nada.
    Fondo,
    Cerrar,
    // Preferencias.
    Preferencias,
    PrefAceptar,
    PrefAuto,
    PrefRevisar,
    PrefAutocorreccion,
    /// Claro, oscuro o el del sistema.
    PrefTema(u8),
    PrefContraste,
    PrefPulgadas(bool),
    MenuMinutos,
    Minutos(u8),
    MenuIdioma,
    Idioma(u8),
    MenuFuente,
    Fuente(u8),
    MenuTam,
    Tam(u8),
    /// Locale of RustyCalc: 0 the default, then `Regional::TODAS`.
    MenuRegional,
    Regional(u8),
    // Plantillas.
    Plantillas,
    Grupo(u8),
    Integrada(u8),
    Propia(u16),
    CarpetaPlantillas,
    GuardarPlantilla,
    PlantillaAceptar,
    // Recuperación.
    Recuperar(u16),
    GuardarEn(u16),
    Descartar(u16),
    RecuperarTodo,
    DescartarTodo,
    MasTarde,
}

pub(super) enum Dialogo {
    Preferencias(Box<super::preferencias::Pref>),
    Plantillas(super::galeria::Galeria),
    NombrePlantilla { pestana: u64, campo: Campo },
    Recuperar(Vec<crate::recuperacion::Huerfana>),
}

#[derive(Default)]
pub(super) struct Comun {
    pub dialogo: Option<Dialogo>,
    pub recup: super::recuperar::Recup,
}

impl App {
    /// Our entries in the Tools menu.
    pub(super) fn opciones_comunes(&self) -> Vec<barra::Opcion> {
        vec![op("Preferencias…", "", Accion::Comun(Op::Preferencias))]
    }
    pub(super) fn hacer_comun(&mut self, o: Op) -> Option<Orden2> {
        match o {
            Op::Fondo => {}
            Op::Cerrar => {
                if matches!(self.comun.dialogo, Some(Dialogo::Recuperar(_))) {
                    return self.hacer_comun(Op::MasTarde);
                }
                self.cerrar_comun();
            }
            Op::Preferencias => self.abrir_preferencias(),
            Op::PrefAceptar | Op::PrefAuto | Op::PrefRevisar | Op::PrefAutocorreccion | Op::PrefTema(_) | Op::PrefContraste | Op::PrefPulgadas(_) | Op::Minutos(_) | Op::Idioma(_) | Op::Fuente(_) | Op::Tam(_) | Op::Regional(_) => self.cambiar_preferencia(o),
            Op::MenuMinutos | Op::MenuIdioma | Op::MenuFuente | Op::MenuTam | Op::MenuRegional => self.desplegar_preferencia(o),
            Op::Plantillas => self.abrir_plantillas(None),
            Op::Grupo(_) | Op::Integrada(_) | Op::Propia(_) => return self.elegir_plantilla(o),
            Op::CarpetaPlantillas => return self.carpeta_plantillas(),
            Op::GuardarPlantilla => self.pedir_nombre_plantilla(),
            Op::PlantillaAceptar => self.guardar_plantilla(),
            Op::Recuperar(_) | Op::GuardarEn(_) | Op::Descartar(_) | Op::RecuperarTodo | Op::DescartarTodo | Op::MasTarde => return self.responder_recuperacion(o),
        }
        None
    }
    pub(super) fn cerrar_comun(&mut self) {
        self.comun.dialogo = None;
        if self.foco == Some(Cual::Comun) {
            self.foco = None;
        }
    }
    pub(super) fn campo_comun(&mut self) -> Option<&mut Campo> {
        match &mut self.comun.dialogo {
            Some(Dialogo::Preferencias(p)) => Some(&mut p.nombre),
            Some(Dialogo::NombrePlantilla { campo, .. }) => Some(campo),
            _ => None,
        }
    }
    /// Teclas con un diálogo común abierto: se las queda todas.
    pub(super) fn tecla_comun(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Option<Orden2>> {
        let d = self.comun.dialogo.as_ref()?;
        let aceptar = match d {
            Dialogo::Preferencias(_) => Some(Op::PrefAceptar),
            Dialogo::NombrePlantilla { .. } => Some(Op::PlantillaAceptar),
            Dialogo::Recuperar(_) => Some(Op::RecuperarTodo),
            Dialogo::Plantillas(_) => None,
        };
        let r = match k {
            Tecla::Esc => self.hacer_comun(Op::Cerrar),
            Tecla::Intro => aceptar.and_then(|o| self.hacer_comun(o)),
            Tecla::Letra('v') if m.ctrl => self.campo_comun().map(|_| Orden2::Pegar),
            Tecla::Letra('c' | 'x') if m.ctrl => {
                let c = self.campo_comun()?;
                let s = c.elegido().to_string();
                if k == Tecla::Letra('x') {
                    c.insertar("");
                }
                (!s.is_empty()).then_some(Orden2::Copiar(s))
            }
            _ => {
                if let Some(c) = self.campo_comun() {
                    c.tecla(k, m, texto);
                } else if let Some(Dialogo::Plantillas(g)) = &mut self.comun.dialogo {
                    g.tecla(k);
                }
                None
            }
        };
        Some(r)
    }
    /// La rueda del ratón sobre un diálogo común.
    pub(super) fn rueda_comun(&mut self, dy: f64) -> bool {
        match &mut self.comun.dialogo {
            Some(Dialogo::Plantillas(g)) => {
                g.desplazar(dy as f32);
                true
            }
            Some(_) => true,
            None => false,
        }
    }
    pub(super) fn pintar_comun(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        self.vigilar_recuperacion();
        if self.comun.dialogo.is_none() {
            return;
        }
        // Modal: lo de debajo no se puede pulsar.
        o.push(Orden::Velo { x: 0., y: 0., w: aw, h: ah, color: 0, alfa: 0.3 });
        self.zonas.push(([0., 0., aw, ah], Accion::Comun(Op::Fondo)));
        match &self.comun.dialogo {
            Some(Dialogo::Preferencias(_)) => self.pintar_preferencias(o, aw, ah, t),
            Some(Dialogo::Plantillas(_)) => self.pintar_plantillas(o, aw, ah, t),
            Some(Dialogo::NombrePlantilla { .. }) => self.pintar_nombre_plantilla(o, aw, ah, t),
            Some(Dialogo::Recuperar(_)) => self.pintar_recuperacion(o, aw, ah, t),
            None => {}
        }
    }
    /// Una orden desde `--guion` (`o:plantillas`, `o:preferencias`, `o:guardar-plantilla`).
    pub fn orden_comun(&mut self, s: &str) -> Option<Orden2> {
        let o = match s.trim() {
            "plantillas" => Op::Plantillas,
            "preferencias" => Op::Preferencias,
            "guardar-plantilla" => Op::GuardarPlantilla,
            _ => return None,
        };
        self.hacer_comun(o)
    }

    // ---------- Piezas de los diálogos ----------

    /// Marco del diálogo; devuelve su esquina.
    pub(super) fn marco_dialogo(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, w: f32, h: f32, titulo: &str, t: &Tema) -> (f32, f32) {
        let (w, h) = (w.min(aw - 8.).max(10.), h.min(ah - 8.).max(10.));
        let (x, y) = (((aw - w) / 2.).max(4.), ((ah - h) / 2.).max(4.));
        o.push(Orden::Velo { x: x + 2., y: y + 3., w, h, color: 0, alfa: 0.18 });
        o.push(Orden::Rect { x, y, w, h, color: t.barra });
        o.extend(dibujo::marco(x, y, w, h, 1., t.linea));
        let c = self.fuentes.buscar("Carlito", true, false);
        let forma = self.fuentes.formar(&c, crate::idioma::tr(titulo));
        o.push(Orden::Texto { x: x + 20., y: y + 30., tam: 17., color: t.texto, forma, giro: 0. });
        (x, y)
    }
    /// Botón con borde; el principal, relleno. Devuelve su ancho.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn boton_dialogo(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, principal: bool, a: Accion, t: &Tema) -> f32 {
        let w = self.ancho(s, TAM, false) + 28.;
        let c = [x, y, w, 30.];
        let encima = dentro(c, self.raton.0, self.raton.1);
        o.push(Orden::Rect { x, y, w, h: 30., color: if principal { t.acento } else if encima { t.encima } else { t.campo } });
        o.extend(dibujo::marco(x, y, w, 30., 1., if encima { t.texto } else if principal { t.acento } else { t.linea }));
        self.rotulo(o, s, x + w / 2., y + 15., TAM, if principal { 0xFFFFFF } else { t.texto }, true);
        self.zonas.push((c, a));
        w
    }
    /// Botón que despliega una lista: «valor ▾».
    #[allow(clippy::too_many_arguments)]
    pub(super) fn desplegable(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, w: f32, a: Accion, t: &Tema) {
        let c = [x, y, w, 26.];
        let encima = dentro(c, self.raton.0, self.raton.1);
        o.push(Orden::Rect { x, y, w, h: 26., color: if encima { t.encima } else { t.campo } });
        o.extend(dibujo::marco(x, y, w, 26., 1., t.linea));
        self.recortado(o, s, x + 8., y + 13., w - 30., TAM, t.texto);
        self.rotulo(o, "▾", x + w - 18., y + 13., TAM, t.tenue, false);
        self.zonas.push((c, a));
    }
    /// Opción redonda con su texto. Devuelve el ancho que ocupa.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn redonda(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, si: bool, a: Accion, t: &Tema) -> f32 {
        let w = self.ancho(s, TAM, false) + 30.;
        let (cx, cy) = (x + 8., y + 13.);
        let circulo = |r: f32| (0..24).map(|i| (i as f32 / 24. * std::f32::consts::TAU).sin_cos()).map(|(s, c)| (cx + c * r, cy + s * r)).collect::<Vec<_>>();
        o.push(Orden::Poligono { puntos: circulo(7.), color: if si { t.acento } else { t.tenue } });
        o.push(Orden::Poligono { puntos: circulo(5.8), color: t.campo });
        if si {
            o.push(Orden::Poligono { puntos: circulo(3.5), color: t.acento });
        }
        self.rotulo(o, s, x + 22., y + 13., TAM, t.texto, false);
        self.zonas.push(([x, y, w, 26.], a));
        w
    }
    /// Campo de texto de una línea de un diálogo.
    pub(super) fn pintar_campo_comun(&mut self, o: &mut Vec<Orden>, c: &Campo, caja: Caja, t: &Tema) {
        o.push(Orden::Rect { x: caja[0], y: caja[1], w: caja[2], h: caja[3], color: t.campo });
        o.extend(dibujo::marco(caja[0], caja[1], caja[2], caja[3], 1., t.acento));
        let cara = self.fuentes.buscar("Carlito", false, false);
        let e = self.pintar_campo(o, c, [caja[0] + 6., caja[1] + 1., caja[2] - 12., caja[3] - 2.], &cara, TAM, t.texto, t);
        self.escritos.push((Cual::Comun, e));
        self.zonas.push((caja, Accion::Campo(Cual::Comun)));
    }

    // ---------- Documentos nuevos a partir de bytes ----------

    /// Pestaña nueva con el documento que hay en `b` (un docx, un xlsx o un csv). Devuelve su número.
    pub(super) fn pestana_de_bytes(&mut self, titulo: String, ext: &str, b: Vec<u8>) -> Result<u64, String> {
        let ext = ext.to_ascii_lowercase();
        // A drawing's recovery copy: its PPTX, tagged `odg`.
        let dibujo = ext == "odg";
        let tipo = if ext == "csv" { Some(Tipo::Abaco) } else if dibujo { Some(Tipo::Proyector) } else { Tipo::de_ext(&ext) };
        let fuentes = &mut self.fuentes;
        // Un archivo raro no debe tumbar la aplicación.
        let r = catch_unwind(AssertUnwindSafe(|| -> Result<(Vista, Option<::hoja::edicion::Editor>), String> {
            match tipo {
                Some(Tipo::Folio) => {
                    let e = documento::edicion::Editor::nuevo(b).map_err(|e| trf!("no se puede editar: {}", e))?;
                    let mut v = VistaWord::nueva(vec![]);
                    v.poner_editor(e, fuentes);
                    v.al_principio();
                    Ok((Vista::Word(Box::new(v)), None))
                }
                Some(Tipo::Abaco) if ext == "csv" => {
                    let l = ::hoja::csv::leer(::hoja::csv::decodificar(b.clone()), titulo.clone());
                    let e = ::hoja::edicion::Editor::nuevo(b, true).map_err(|e| e.to_string())?;
                    Ok((Vista::Hoja(Box::new(VistaHoja::nueva(l))), Some(e)))
                }
                Some(Tipo::Abaco) => {
                    let mut q = ooxml::Paquete::de_bytes(b.clone()).map_err(|e| e.to_string())?;
                    let l = Libro::de_paquete(&mut q, &mut |_| {}).map_err(|e| e.to_string())?;
                    if l.hojas.iter().any(|h| h.incompleta) {
                        return Err("no se ha podido leer entero".into());
                    }
                    let e = ::hoja::edicion::Editor::nuevo(b, false).map_err(|e| e.to_string())?;
                    Ok((Vista::Hoja(Box::new(VistaHoja::nueva(l))), Some(e)))
                }
                Some(Tipo::Proyector) => {
                    let e = presentacion::edicion::Editor::nuevo(b).map_err(|e| trf!("no se puede editar: {}", e))?;
                    let mut v = super::proyector::VistaLaminas::nueva(e);
                    if dibujo {
                        v.poner_dibujo(Some(Box::default()));
                    }
                    Ok((Vista::Laminas(Box::new(v)), None))
                }
                None => Err("este tipo de documento no se puede crear aquí".into()),
            }
        }))
        .unwrap_or_else(|_| Err("tiene algo que RustyOffice no sabe leer".into()))?;
        let id = self.sig;
        self.anadir_nueva(titulo, r.0);
        if let Some(p) = self.pestanas.last_mut() {
            p.editor = r.1;
        }
        Ok(id)
    }
    /// Título libre para un documento nuevo: «Factura 1», «Factura 2»…
    pub(super) fn titulo_libre(&self, base: &str) -> String {
        let n = (1..).find(|n| !self.pestanas.iter().any(|p| p.titulo.starts_with(&format!("{base} {n}")))).unwrap_or(1);
        format!("{base} {n}")
    }
    /// Abre una plantilla (o un documento que sirve de base) como documento nuevo sin título.
    pub(super) fn desde_plantilla(&mut self, ruta: &Path) {
        let base = ruta.file_stem().map_or("Sin título".into(), |s| s.to_string_lossy().into_owned());
        let titulo = self.titulo_libre(&base);
        let ext = ruta.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let r = (|| {
            use std::io::Read;
            let f = std::fs::File::open(ruta).map_err(|e| trf!("No se puede leer la plantilla: {}", e))?;
            let mut b = vec![];
            f.take(plantillas::MAX_PLANTILLA + 1).read_to_end(&mut b).map_err(|e| e.to_string())?;
            if b.len() as u64 > plantillas::MAX_PLANTILLA {
                return Err("La plantilla es demasiado grande.".to_string());
            }
            let (b, ext) = plantillas::a_documento(b, &ext)?;
            self.pestana_de_bytes(titulo.clone(), ext, b).map(|_| ())
        })();
        if let Err(e) = r {
            self.anadir_nueva(titulo, Vista::Error(e));
        }
    }
}
