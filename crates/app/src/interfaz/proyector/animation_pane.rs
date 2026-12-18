//! Animation pane (Animation > Animation Pane…): the effects of the slide in view in the order
//! they play. Each one can be moved, removed, changed, started on click, with or after the
//! previous one, delayed and lengthened; the preview plays the slide's effects full screen.
use super::super::dialogo::{numero, Act, Contenido, Control, Dialogo};
use super::*;
use presentacion::animacion::{Efecto, Inicio};
use presentacion::animation_pane::{PaneEffect, MAX_MS};

const LIST: u8 = 10;
const EFFECT: u8 = 11;
const START: u8 = 12;
const DIRECTION: u8 = 13;
const DELAY: u8 = 14;
const DURATION: u8 = 15;
const UP: u8 = 20;
const DOWN: u8 = 21;
const REMOVE: u8 = 22;
const APPLY: u8 = 23;
const PREVIEW: u8 = 24;

/// Effects the pane offers: label, effect and whether it is an exit.
const CHOICES: [(&str, Efecto, bool); 16] = [
    ("Entrada: Aparecer", Efecto::Aparecer, false),
    ("Entrada: Desvanecer", Efecto::Desvanecer, false),
    ("Entrada: Volar", Efecto::Volar(Dir::Aba), false),
    ("Entrada: Barrido", Efecto::Barrido(Dir::Izq), false),
    ("Entrada: Zoom", Efecto::Zoom, false),
    ("Salida: Desaparecer", Efecto::Aparecer, true),
    ("Salida: Desvanecer", Efecto::Desvanecer, true),
    ("Salida: Volar", Efecto::Volar(Dir::Aba), true),
    ("Salida: Barrido", Efecto::Barrido(Dir::Izq), true),
    ("Salida: Zoom", Efecto::Zoom, true),
    ("Énfasis: Pulso", Efecto::Pulso, false),
    ("Énfasis: Girar", Efecto::Girar, false),
    ("Trayectoria a la derecha", Efecto::Trayecto(250, 0), false),
    ("Trayectoria a la izquierda", Efecto::Trayecto(-250, 0), false),
    ("Trayectoria hacia abajo", Efecto::Trayecto(0, 250), false),
    ("Trayectoria hacia arriba", Efecto::Trayecto(0, -250), false),
];
const STARTS: [(&str, Inicio); 3] = [("Al hacer clic", Inicio::Clic), ("Con la anterior", Inicio::ConAnterior), ("Después de la anterior", Inicio::TrasAnterior)];
const DIRECTIONS: [(&str, Dir); 4] = [("Desde abajo", Dir::Aba), ("Desde la izquierda", Dir::Izq), ("Desde la derecha", Dir::Der), ("Desde arriba", Dir::Arr)];

/// Position in `CHOICES` of an effect (a path goes to the nearest of the four).
fn choice_of(e: Efecto, salida: bool) -> Option<usize> {
    CHOICES.iter().position(|(_, c, s)| {
        *s == salida
            && match (c, e) {
                (Efecto::Volar(_), Efecto::Volar(_)) | (Efecto::Barrido(_), Efecto::Barrido(_)) => true,
                (Efecto::Trayecto(cx, cy), Efecto::Trayecto(x, y)) => {
                    if x.abs() >= y.abs() { cx.signum() == x.signum() && *cy == 0 } else { cy.signum() == y.signum() && *cx == 0 }
                }
                (a, b) => *a == b,
            }
    })
}
fn direction_of(e: Efecto) -> Option<Dir> {
    match e {
        Efecto::Volar(d) | Efecto::Barrido(d) => Some(d),
        _ => None,
    }
}
/// Seconds as typed in the fields: a comma for decimals, at most two of them.
fn seconds(ms: u32) -> String {
    let s = format!("{:.2}", ms as f64 / 1000.);
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    s.replace('.', ",")
}
/// One line of the list.
fn label(k: usize, e: &PaneEffect) -> String {
    let efecto = match e.efecto.and_then(|x| choice_of(x, e.salida)) {
        Some(c) => crate::idioma::tr(CHOICES[c].0).to_string(),
        None => crate::idioma::tr("Otro efecto").to_string(),
    };
    let nombre = if e.name.is_empty() { crate::idioma::tr("Forma").to_string() } else { e.name.clone() };
    let inicio = match e.inicio {
        Inicio::Clic => "",
        Inicio::ConAnterior => "  ↔",
        Inicio::TrasAnterior => "  →",
    };
    let largo = if e.dur_ms > 1 { format!(" · {} s", seconds(e.dur_ms)) } else { String::new() };
    format!("{}.{inicio}  {nombre} · {efecto}{largo}", k + 1)
}

pub(in crate::interfaz) struct AnimationPane {
    effects: Vec<PaneEffect>,
    sel: usize,
}

impl App {
    pub(super) fn open_animation_pane(&mut self) {
        if let Err(e) = self.preparar_laminas() {
            self.anotar(e);
            return;
        }
        let Some(v) = self.laminas() else { return };
        let i = v.actual;
        let Some(e) = v.editor.as_mut() else { return };
        if !e.animations_editable(i) {
            self.anotar("esta diapositiva tiene animaciones que aquí no se saben cambiar");
            return;
        }
        let effects = e.animation_list(i);
        // The effect of the chosen shape, if it has one.
        let elegida = v.sel.first().copied();
        let sel = elegida.and_then(|id| effects.iter().position(|x| x.shape == Some(id))).unwrap_or(0);
        let campos = effects.get(sel).map(|x| vec![(DELAY, seconds(x.delay_ms)), (DURATION, seconds(x.dur_ms))]).unwrap_or_default();
        self.abrir_dialogo(Box::new(AnimationPane { effects, sel }), campos, LIST);
    }
}

impl AnimationPane {
    /// Reads the list again after a change, keeping the chosen effect in view.
    fn reload(&mut self, app: &mut App, d: &mut Dialogo, sel: usize) {
        let Some(v) = app.laminas() else { return };
        let i = v.actual;
        self.effects = v.editor.as_mut().map(|e| e.animation_list(i)).unwrap_or_default();
        self.sel = sel.min(self.effects.len().saturating_sub(1));
        self.fields(d);
    }
    fn fields(&self, d: &mut Dialogo) {
        if let Some(x) = self.effects.get(self.sel) {
            d.poner(DELAY, &seconds(x.delay_ms));
            d.poner(DURATION, &seconds(x.dur_ms));
        }
    }
    /// Runs a change on the slide in view; a failure is shown in the dialog.
    fn change(&mut self, app: &mut App, d: &mut Dialogo, sel: usize, f: impl FnOnce(&mut presentacion::edicion::Editor, usize) -> Result<(), String>) {
        let r = app.en_laminas(|v, _| {
            let i = v.actual;
            f(v.editor.as_mut().ok_or("no se puede editar")?, i)
        });
        if r.is_none() {
            d.nota = app.pestanas.get(app.actual).and_then(|p| p.nota.clone());
        }
        self.reload(app, d, sel);
    }
    /// Delay and duration typed in the fields.
    fn timing(&self, d: &Dialogo) -> Result<(u32, Option<u32>), String> {
        let ms = |id: u8| numero(d.texto(id)).filter(|x| *x >= 0. && *x * 1000. <= MAX_MS as f64).map(|x| (x * 1000.).round() as u32);
        let delay = ms(DELAY).ok_or("el retraso tiene que ser un número de segundos")?;
        let dur = ms(DURATION).ok_or("la duración tiene que ser un número de segundos")?;
        // An appearance has no length to change.
        let cambia = self.effects.get(self.sel).is_some_and(|x| x.dur_ms > 1);
        Ok((delay, (cambia && dur > 0).then_some(dur)))
    }
    fn apply_timing(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let Some(x) = self.effects.get(self.sel) else { return Ok(()) };
        let (delay, dur) = self.timing(d)?;
        if delay == x.delay_ms && dur.is_none_or(|v| v == x.dur_ms) {
            return Ok(());
        }
        let k = self.sel;
        self.change(app, d, k, |e, i| e.set_animation_timing(i, k, delay, dur));
        d.nota.clone().map_or(Ok(()), Err)
    }
}

impl Contenido for AnimationPane {
    fn titulo(&self) -> String {
        "Panel de animación".into()
    }
    fn ancho(&self) -> f32 {
        600.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        if self.effects.is_empty() {
            return vec![vec![Control::Tenue("Esta diapositiva no tiene animaciones. Elige una forma y usa el menú Animación.".into())]];
        }
        let opciones = self.effects.iter().enumerate().map(|(k, e)| label(k, e)).collect();
        let mut v = vec![vec![Control::Lista { id: LIST, ancho: 560., filas: 8, opciones, elegida: self.sel }]];
        v.push(vec![
            Control::Boton { id: UP, texto: "Subir".into() },
            Control::Boton { id: DOWN, texto: "Bajar".into() },
            Control::Boton { id: REMOVE, texto: "Quitar".into() },
            Control::Boton { id: PREVIEW, texto: "Vista previa".into() },
        ]);
        let Some(x) = self.effects.get(self.sel) else { return v };
        let efectos: Vec<String> = CHOICES.iter().map(|c| c.0.to_string()).collect();
        match x.efecto.and_then(|e| choice_of(e, x.salida)) {
            Some(c) => v.push(vec![Control::Rotulo("Efecto".into()), Control::Desplegable { id: EFFECT, ancho: 260., opciones: efectos, elegida: c }]),
            None => v.push(vec![Control::Rotulo("Efecto".into()), Control::Tenue("Otro efecto (se conserva tal cual)".into())]),
        }
        let inicio = STARTS.iter().position(|s| s.1 == x.inicio).unwrap_or(0);
        v.push(vec![Control::Rotulo("Inicio".into()), Control::Desplegable { id: START, ancho: 260., opciones: STARTS.iter().map(|s| s.0.to_string()).collect(), elegida: inicio }]);
        if let Some(dir) = x.efecto.and_then(direction_of) {
            let k = DIRECTIONS.iter().position(|d| d.1 == dir).unwrap_or(0);
            v.push(vec![Control::Rotulo("Dirección".into()), Control::Desplegable { id: DIRECTION, ancho: 260., opciones: DIRECTIONS.iter().map(|s| s.0.to_string()).collect(), elegida: k }]);
        }
        let mut t = vec![Control::Rotulo("Retraso (s)".into()), Control::Campo { id: DELAY, ancho: 70. }];
        if x.dur_ms > 1 {
            t.extend([Control::Rotulo("Duración (s)".into()), Control::Campo { id: DURATION, ancho: 70. }]);
        }
        t.push(Control::Boton { id: APPLY, texto: "Aplicar".into() });
        v.push(t);
        v
    }
    fn boton(&self) -> Option<&'static str> {
        None
    }
    fn tocar(&mut self, app: &mut App, d: &mut Dialogo, a: Act) {
        let k = self.sel;
        match a {
            Act::Elegir(LIST, i) if (i as usize) < self.effects.len() => {
                self.sel = i as usize;
                self.fields(d);
            }
            Act::Elegir(EFFECT, c) => {
                let Some(x) = self.effects.get(k) else { return };
                let Some(&(_, mut e, salida)) = CHOICES.get(c as usize) else { return };
                // Flying and wiping keep the side they had.
                if let (Some(dir), Efecto::Volar(_) | Efecto::Barrido(_)) = (x.efecto.and_then(direction_of), e) {
                    e = match e {
                        Efecto::Volar(_) => Efecto::Volar(dir),
                        _ => Efecto::Barrido(dir),
                    };
                }
                self.change(app, d, k, |ed, i| ed.set_animation_effect(i, k, e, salida));
            }
            Act::Elegir(DIRECTION, c) => {
                let Some(x) = self.effects.get(k) else { return };
                let Some(&(_, dir)) = DIRECTIONS.get(c as usize) else { return };
                let e = match x.efecto {
                    Some(Efecto::Volar(_)) => Efecto::Volar(dir),
                    Some(Efecto::Barrido(_)) => Efecto::Barrido(dir),
                    _ => return,
                };
                let salida = x.salida;
                self.change(app, d, k, |ed, i| ed.set_animation_effect(i, k, e, salida));
            }
            Act::Elegir(START, c) => {
                let Some(&(_, inicio)) = STARTS.get(c as usize) else { return };
                self.change(app, d, k, |ed, i| ed.set_animation_start(i, k, inicio));
            }
            Act::Boton(UP) if k > 0 => self.change(app, d, k - 1, |ed, i| ed.move_animation(i, k, k - 1)),
            Act::Boton(DOWN) if k + 1 < self.effects.len() => self.change(app, d, k + 1, |ed, i| ed.move_animation(i, k, k + 1)),
            Act::Boton(REMOVE) if k < self.effects.len() => self.change(app, d, k, |ed, i| ed.delete_animation(i, k)),
            Act::Boton(APPLY) => {
                if let Err(e) = self.apply_timing(app, d) {
                    d.nota = Some(e);
                }
            }
            Act::Boton(PREVIEW) => {
                if let Err(e) = self.apply_timing(app, d) {
                    d.nota = Some(e);
                    return;
                }
                d.cerrar = true;
                app.start_preview();
            }
            _ => {}
        }
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        self.apply_timing(app, d)
    }
}

#[cfg(test)]
mod tests;
