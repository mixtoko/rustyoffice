//! Tools > Preferences: user name, recovery, theme, spell checker, units, the font of new
//! documents and the locale of spreadsheets.
use super::comun::{Dialogo, Op};
use super::*;
use crate::ajustes;
use ::ooxml::regional::Regional;

/// Choices for the recovery interval, in minutes (0 = never).
const MINUTOS: [u32; 8] = [0, 1, 2, 5, 10, 15, 30, 60];

pub(super) struct Pref {
    pub nombre: Campo,
    minutos: u32,
    auto: bool,
    /// 0 light, 1 dark, 2 the desktop's.
    tema: u8,
    contraste: bool,
    idioma: String,
    /// Installed dictionaries, as `es-ES`.
    idiomas: Vec<String>,
    pulgadas: bool,
    fuente: String,
    tam: f32,
    revisar: bool,
    autocorreccion: bool,
    /// `None`: what the interface language and the system give.
    regional: Option<Regional>,
}
/// Text of the locale choice.
fn regional_texto(r: Option<Regional>) -> String {
    match r {
        Some(r) => crate::idioma::tr(crate::regional::nombre(r)).to_string(),
        None => trf!("Predeterminada: {}", crate::idioma::tr(crate::regional::nombre(crate::regional::por_defecto()))),
    }
}

fn cada(m: u32) -> String {
    match m {
        0 => "Nunca".into(),
        1 => "Cada minuto".into(),
        m => trf!("Cada {} minutos", m),
    }
}
fn tam_texto(t: f32) -> String {
    format!("{t}").replace('.', ",")
}

impl App {
    pub(super) fn abrir_preferencias(&mut self) {
        // Another window of the suite may have changed them.
        let a = ajustes::releer();
        let (revisar, autocorreccion) = self.ortografia_activa();
        let idioma = a.idioma();
        let mut idiomas: Vec<String> = ::ortografia::disponibles().into_iter().map(|c| c.replace('_', "-")).collect();
        if !idiomas.contains(&idioma) {
            idiomas.insert(0, idioma.clone());
        }
        let tema = match ajustes::tema() {
            Some(false) => 0,
            Some(true) => 1,
            None => 2,
        };
        let p = Pref {
            nombre: Campo::nuevo(&a.nombre()),
            minutos: a.minutos(),
            auto: a.guardar_auto(),
            tema,
            contraste: super::herramientas::contraste::alto(),
            idioma,
            idiomas,
            pulgadas: a.unidades() == ajustes::Unidades::Pulgadas,
            fuente: a.fuente(),
            tam: a.tam(),
            revisar,
            autocorreccion,
            regional: crate::regional::guardada(&a),
        };
        self.comun.dialogo = Some(Dialogo::Preferencias(Box::new(p)));
        self.foco = Some(Cual::Comun);
    }
    fn pref(&mut self) -> Option<&mut Pref> {
        match &mut self.comun.dialogo {
            Some(Dialogo::Preferencias(p)) => Some(p),
            _ => None,
        }
    }
    pub(super) fn desplegar_preferencia(&mut self, o: Op) {
        let Some(c) = self.zonas.iter().find(|z| z.1 == Accion::Comun(o)).map(|z| z.0) else { return };
        let Some(p) = self.pref() else { return };
        let marca = |si: bool, s: String| format!("{}{s}", if si { "✓ " } else { "     " });
        let v = match o {
            Op::MenuMinutos => MINUTOS.iter().enumerate().map(|(i, m)| op(marca(*m == p.minutos, cada(*m)), "", Accion::Comun(Op::Minutos(i as u8)))).collect(),
            Op::MenuIdioma => p.idiomas.iter().enumerate().take(200).map(|(i, c)| op(marca(*c == p.idioma, ortografia::nombre_idioma(c)), "", Accion::Comun(Op::Idioma(i as u8)))).collect(),
            Op::MenuFuente => hoja::FUENTES.iter().enumerate().map(|(i, f)| op(marca(*f == p.fuente, f.to_string()), "", Accion::Comun(Op::Fuente(i as u8)))).collect(),
            Op::MenuTam => hoja::TAMANOS.iter().enumerate().map(|(i, t)| op(marca(*t == p.tam, tam_texto(*t)), "", Accion::Comun(Op::Tam(i as u8)))).collect(),
            Op::MenuRegional => std::iter::once(None)
                .chain(Regional::TODAS.map(Some))
                .enumerate()
                .map(|(i, r)| op(marca(r == p.regional, regional_texto(r)), "", Accion::Comun(Op::Regional(i as u8))))
                .collect(),
            _ => return,
        };
        self.pos_menu = (c[0], c[1] + c[3] + 1.);
        self.abrir_menu(c[0], c[1] + c[3] + 1., v);
    }
    pub(super) fn cambiar_preferencia(&mut self, o: Op) {
        if o == Op::PrefAceptar {
            return self.aceptar_preferencias();
        }
        let Some(p) = self.pref() else { return };
        match o {
            Op::PrefAuto => p.auto = !p.auto,
            Op::PrefRevisar => p.revisar = !p.revisar,
            Op::PrefAutocorreccion => p.autocorreccion = !p.autocorreccion,
            Op::PrefTema(t) => p.tema = t.min(2),
            Op::PrefContraste => p.contraste = !p.contraste,
            Op::PrefPulgadas(s) => p.pulgadas = s,
            Op::Minutos(i) => p.minutos = MINUTOS.get(i as usize).copied().unwrap_or(p.minutos),
            Op::Idioma(i) => p.idioma = p.idiomas.get(i as usize).cloned().unwrap_or_default(),
            Op::Fuente(i) => p.fuente = hoja::FUENTES.get(i as usize).map_or(p.fuente.clone(), |f| f.to_string()),
            Op::Tam(i) => p.tam = hoja::TAMANOS.get(i as usize).copied().unwrap_or(p.tam),
            Op::Regional(i) => p.regional = (i as usize).checked_sub(1).and_then(|i| Regional::TODAS.get(i).copied()),
            _ => {}
        }
    }
    fn aceptar_preferencias(&mut self) {
        let Some(Dialogo::Preferencias(p)) = self.comun.dialogo.take() else { return };
        self.foco = None;
        let nombre: String = p.nombre.texto.trim().chars().filter(|c| !c.is_control()).take(120).collect();
        let sistema = ajustes::nombre_del_sistema();
        let idioma_antes = ajustes::idioma();
        let r = ajustes::cambiar(|a| {
            // The system name is the default: only a different one is stored.
            if nombre.is_empty() || nombre == sistema {
                a.quitar("nombre");
            } else {
                a.poner("nombre", &nombre);
            }
            a.poner("recuperacion_minutos", p.minutos.to_string());
            a.poner("guardar_automaticamente", if p.auto { "si" } else { "no" });
            a.poner("idioma", &p.idioma);
            a.poner("unidades", if p.pulgadas { "pulgadas" } else { "cm" });
            a.poner("fuente", &p.fuente);
            a.poner("tam", p.tam.to_string());
            match p.regional {
                Some(r) => a.poner(crate::regional::CLAVE, r.convenciones().codigo),
                None => a.quitar(crate::regional::CLAVE),
            }
            if p.contraste {
                a.poner(super::herramientas::contraste::CLAVE, "alto");
            } else {
                a.quitar(super::herramientas::contraste::CLAVE);
            }
        });
        super::herramientas::contraste::poner(p.contraste);
        // Spreadsheets are drawn with it from the next frame; files do not change.
        let ahora = match p.regional {
            Some(r) => r,
            None => crate::regional::por_defecto(),
        };
        if cfg!(test) {
            ::ooxml::regional::fijar_en_hilo(Some(ahora));
        } else {
            ::ooxml::regional::fijar(ahora);
        }
        if let Err(e) = r {
            self.anotar(e);
        }
        ajustes::poner_tema(match p.tema {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        });
        match p.tema {
            0 | 1 => self.oscuro = p.tema == 1,
            _ => {
                let em = self.emisor.clone();
                std::thread::spawn(move || {
                    if let Some(o) = crate::tema_del_sistema() {
                        em(Evento::Oscuro(o))
                    }
                });
            }
        }
        self.poner_ortografia(p.revisar, p.autocorreccion);
        if idioma_antes != p.idioma && !cfg!(test) {
            // Texts without a language of their own are checked again with the new one.
            crate::vista_word::ortografia::refrescar_idioma_defecto();
            for t in &mut self.pestanas {
                match &mut t.vista {
                    Vista::Word(v) => v.erratas.olvidar(),
                    Vista::Hoja(v) => v.orto.olvidar(),
                    Vista::Laminas(v) => v.erratas.olvidar(),
                    _ => {}
                }
            }
        }
    }

    pub(super) fn pintar_preferencias(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(Dialogo::Preferencias(p)) = &self.comun.dialogo else { return };
        let (nombre, minutos, auto, tema, idioma, pulgadas, fuente, tam, revisar, autoc, regional) =
            (p.nombre.clone(), p.minutos, p.auto, p.tema, p.idioma.clone(), p.pulgadas, p.fuente.clone(), p.tam, p.revisar, p.autocorreccion, p.regional);
        let contraste = p.contraste;
        const FILA: f32 = 36.;
        let (w, h) = (600., 56. + 11. * FILA + 66.);
        let (x, y) = self.marco_dialogo(o, aw, ah, w, h, "Preferencias", t);
        let (xl, xc) = (x + 22., x + 210.);
        let fila = |i: f32| y + 56. + i * FILA;
        let etiqueta = |a: &mut App, o: &mut Vec<Orden>, s: &str, i: f32| {
            a.rotulo(o, s, xl, fila(i) + 13., TAM, t.texto, false);
        };
        // Who you are.
        etiqueta(self, o, "Tu nombre", 0.);
        self.pintar_campo_comun(o, &nombre, [xc, fila(0.), w - 242., 26.], t);
        self.rotulo(o, "Para comentarios y control de cambios", xc, fila(0.) + 38., 12., t.tenue, false);
        // Recovery and autosave.
        etiqueta(self, o, "Copia de recuperación", 1.4);
        self.desplegable(o, &cada(minutos), xc, fila(1.4), 200., Accion::Comun(Op::MenuMinutos), t);
        self.marca_dialogo(o, "Guardar automáticamente los que ya tienen nombre", xc, fila(2.4), auto, Accion::Comun(Op::PrefAuto), t);
        // Look.
        etiqueta(self, o, "Tema", 3.4);
        let mut xr = xc;
        for (i, s) in ["Claro", "Oscuro", "Del sistema"].iter().enumerate() {
            xr += self.redonda(o, s, xr, fila(3.4), tema == i as u8, Accion::Comun(Op::PrefTema(i as u8)), t) + 8.;
        }
        self.marca_dialogo(o, "Alto contraste", xc, fila(4.2), contraste, Accion::Comun(Op::PrefContraste), t);
        // Spell checker.
        etiqueta(self, o, "Idioma del corrector", 5.2);
        self.desplegable(o, &ortografia::nombre_idioma(&idioma), xc, fila(5.2), 220., Accion::Comun(Op::MenuIdioma), t);
        self.marca_dialogo(o, "Revisar la ortografía al escribir", xc, fila(6.2), revisar, Accion::Comun(Op::PrefRevisar), t);
        self.marca_dialogo(o, "Autocorrección al escribir", xc, fila(7.), autoc, Accion::Comun(Op::PrefAutocorreccion), t);
        // Units and new documents.
        etiqueta(self, o, "Unidades", 8.);
        let w1 = self.redonda(o, "Centímetros", xc, fila(8.), !pulgadas, Accion::Comun(Op::PrefPulgadas(false)), t);
        self.redonda(o, "Pulgadas", xc + w1 + 8., fila(8.), pulgadas, Accion::Comun(Op::PrefPulgadas(true)), t);
        etiqueta(self, o, "Letra de los nuevos", 9.);
        self.desplegable(o, &fuente, xc, fila(9.), 190., Accion::Comun(Op::MenuFuente), t);
        self.desplegable(o, &tam_texto(tam), xc + 198., fila(9.), 70., Accion::Comun(Op::MenuTam), t);
        // Numbers, dates and function names in spreadsheets.
        etiqueta(self, o, "Configuración regional", 10.);
        self.desplegable(o, &regional_texto(regional), xc, fila(10.), 300., Accion::Comun(Op::MenuRegional), t);
        let yb = y + h - 46.;
        let mut bx = x + w - 20.;
        for (s, a, principal) in [("Cancelar", Op::Cerrar, false), ("Aceptar", Op::PrefAceptar, true)] {
            bx -= self.ancho(s, TAM, false) + 28.;
            self.boton_dialogo(o, s, bx, yb, principal, Accion::Comun(a), t);
            bx -= 8.;
        }
    }
    /// Check box with its label.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn marca_dialogo(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, si: bool, a: Accion, t: &Tema) {
        self.pintar_marca(o, [x + 1., y + 6., 14., 14.], si, t);
        let w = self.rotulo(o, s, x + 24., y + 13., TAM, t.texto, false);
        self.zonas.push(([x, y, w + 30., 26.], a));
    }
}

#[cfg(test)]
mod pruebas {
    use super::super::pruebas::Banco;
    use super::*;

    #[test]
    fn dialogo_de_preferencias() {
        let mut b = Banco::nuevo();
        b.app.hacer(Accion::Orto(ortografia::Oo::Herramientas));
        let m = b.app.menu.clone().expect("menú Herramientas");
        let barra::Lista::Opciones(v) = &m.que else { panic!() };
        assert!(v.iter().any(|o| o.orden == Some(Accion::Comun(Op::Preferencias))));
        b.app.menu = None;
        b.app.hacer(Accion::Comun(Op::Preferencias));
        b.pintar();
        // Writing the name, choosing in a list and ticking boxes.
        b.app.tecla(Tecla::Letra('a'), Mods { ctrl: true, ..Default::default() }, None);
        for c in "Ana".chars() {
            b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
        }
        b.accion(Accion::Comun(Op::MenuMinutos));
        assert!(b.app.menu.is_some());
        b.accion(Accion::Comun(Op::Minutos(3)));
        b.accion(Accion::Comun(Op::PrefAuto));
        b.accion(Accion::Comun(Op::PrefTema(1)));
        b.accion(Accion::Comun(Op::PrefPulgadas(true)));
        let Some(Dialogo::Preferencias(p)) = &b.app.comun.dialogo else { panic!() };
        assert_eq!((p.nombre.texto.as_str(), p.minutos, p.auto, p.tema, p.pulgadas), ("Ana", 5, true, 1, true));
        // Esc cancels without touching anything.
        b.tecla(Tecla::Esc, false);
        assert!(b.app.comun.dialogo.is_none() && !b.app.oscuro);
        b.app.hacer(Accion::Comun(Op::Preferencias));
        b.pintar();
        b.accion(Accion::Comun(Op::PrefTema(1)));
        b.accion(Accion::Comun(Op::PrefAceptar));
        assert!(b.app.comun.dialogo.is_none());
        assert!(b.app.oscuro, "el tema se aplica al aceptar");
        // High contrast: ticked, accepted, painted with it.
        b.app.hacer(Accion::Comun(Op::Preferencias));
        b.pintar();
        b.accion(Accion::Comun(Op::PrefContraste));
        b.accion(Accion::Comun(Op::PrefAceptar));
        assert_eq!((b.app.tema().fondo, b.app.tema().texto), (0x000000, 0xFFFFFF));
    }
}
