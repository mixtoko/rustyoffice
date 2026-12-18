//! Slide Show menu and its dialogs: show settings (which slides, loop until Esc, timings) and
//! custom shows (named lists of slides, typed as "1, 3, 5-7").
use super::super::dialogo::{numero, Act, Contenido, Control, Dialogo};
use super::*;
use presentacion::edicion::{CustomShow, ShowRange, ShowSettings};

const RANGE: u8 = 10;
const FROM: u8 = 11;
const LOOP: u8 = 12;
const TIMINGS: u8 = 13;
const CUSTOM: u8 = 14;
const REHEARSE: u8 = 15;

const LIST: u8 = 20;
const NAME: u8 = 21;
const SLIDES: u8 = 22;
const NEW: u8 = 23;
const SAVE: u8 = 24;
const REMOVE: u8 = 25;
const PRESENT: u8 = 26;

/// Slides as typed: numbers from 1 and ranges, separated by commas or spaces.
pub(super) fn parse_slides(s: &str, n: usize) -> Result<Vec<usize>, String> {
    let mut v = vec![];
    for parte in s.split([',', ';', ' ']).map(str::trim).filter(|p| !p.is_empty()) {
        let num = |x: &str| x.trim().parse::<usize>().ok().filter(|k| *k >= 1 && *k <= n);
        let (a, b) = match parte.split_once('-') {
            Some((a, b)) => (num(a), num(b)),
            None => (num(parte), num(parte)),
        };
        let (Some(a), Some(b)) = (a, b) else { return Err(trf!("«{}» no es una diapositiva entre 1 y {}", parte, n)) };
        let paso: Box<dyn Iterator<Item = usize>> = if a <= b { Box::new(a..=b) } else { Box::new((b..=a).rev()) };
        v.extend(paso.map(|k| k - 1));
        if v.len() > 5000 {
            return Err("demasiadas diapositivas".into());
        }
    }
    if v.is_empty() {
        return Err("escribe qué diapositivas, por ejemplo 1, 3, 5-7".into());
    }
    Ok(v)
}
/// The opposite: "1, 3, 5-7".
pub(super) fn format_slides(v: &[usize]) -> String {
    let mut out: Vec<String> = vec![];
    let mut k = 0;
    while k < v.len() {
        let mut j = k;
        while j + 1 < v.len() && v[j + 1] == v[j] + 1 {
            j += 1;
        }
        out.push(if j > k + 1 { format!("{}-{}", v[k] + 1, v[j] + 1) } else { (k..=j).map(|x| (v[x] + 1).to_string()).collect::<Vec<_>>().join(", ") });
        k = j + 1;
    }
    out.join(", ")
}

impl App {
    fn show_settings_now(&mut self) -> Option<(ShowSettings, usize)> {
        if let Err(e) = self.preparar_laminas() {
            self.anotar(e);
            return None;
        }
        let v = self.laminas()?;
        let n = v.num();
        Some((v.editor.as_mut()?.show_settings(), n))
    }
    pub(super) fn menu_show(&mut self) {
        let custom = self.show_settings_now().map(|s| s.0.custom).unwrap_or_default();
        let mut v = vec![op("Desde el principio", "F5", Accion::Presentar), op("Desde la diapositiva actual", "Mayús+F5", Accion::PresentarAqui)];
        for (k, c) in custom.iter().enumerate().take(20) {
            v.push(op(trf!("Presentar «{}»", c.name), "", Accion::Proyector(Op::Extra(OpX::PresentCustom(k as u8)))));
        }
        v.extend([
            raya(),
            op("Ensayar los tiempos", "", Accion::Proyector(Op::Extra(OpX::Rehearse))),
            op("Configuración de la presentación…", "", Accion::Proyector(Op::Extra(OpX::ShowSettings))),
            op("Presentaciones personalizadas…", "", Accion::Proyector(Op::Extra(OpX::CustomShows))),
        ]);
        self.menu_op(Op::Extra(OpX::MenuShow), v);
    }
    /// Presents custom show `k` from the menu.
    pub(super) fn present_custom(&mut self, k: usize) -> Option<Orden2> {
        let slides = self.show_settings_now()?.0.custom.get(k)?.slides.clone();
        let o = self.presentar(false)?;
        let p = self.pase.as_mut()?;
        // Hidden slides stay hidden.
        let v: Vec<usize> = slides.into_iter().filter(|k| p.orden.contains(k)).collect();
        if !v.is_empty() {
            (p.orden, p.i) = (v, 0);
        }
        Some(o)
    }
    pub(super) fn open_show_settings(&mut self) {
        let Some((s, n)) = self.show_settings_now() else { return };
        let desde = match s.range {
            ShowRange::From(k) => k + 1,
            _ => 1,
        };
        self.abrir_dialogo(Box::new(SettingsDialog { s, n }), vec![(FROM, desde.to_string())], RANGE);
    }
    pub(super) fn open_custom_shows(&mut self) {
        let Some((s, n)) = self.show_settings_now() else { return };
        let campos = s.custom.first().map(|c| vec![(NAME, c.name.clone()), (SLIDES, format_slides(&c.slides))]).unwrap_or_default();
        self.abrir_dialogo(Box::new(CustomDialog { s, n, sel: 0 }), campos, LIST);
    }
    fn save_show_settings(&mut self, s: &ShowSettings) -> Result<(), String> {
        self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_show_settings(s)).ok_or_else(|| self.pestanas.get(self.actual).and_then(|p| p.nota.clone()).unwrap_or_default())
    }
}

struct SettingsDialog {
    s: ShowSettings,
    n: usize,
}
impl SettingsDialog {
    fn range_index(&self) -> usize {
        match self.s.range {
            ShowRange::All => 0,
            ShowRange::From(_) => 1,
            ShowRange::Custom(c) => 2 + c,
        }
    }
}
impl Contenido for SettingsDialog {
    fn titulo(&self) -> String {
        "Configuración de la presentación".into()
    }
    fn ancho(&self) -> f32 {
        520.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let mut opciones = vec!["Todas las diapositivas".to_string(), "Desde la diapositiva".to_string()];
        opciones.extend(self.s.custom.iter().map(|c| trf!("Personalizada: {}", c.name)));
        let mut fila = vec![Control::Rotulo("Diapositivas".into()), Control::Desplegable { id: RANGE, ancho: 260., opciones, elegida: self.range_index() }];
        if matches!(self.s.range, ShowRange::From(_)) {
            fila.push(Control::Campo { id: FROM, ancho: 60. });
        }
        vec![
            fila,
            vec![Control::Casilla { id: LOOP, texto: "Repetir hasta pulsar Esc".into(), si: self.s.looping }],
            vec![Control::Casilla { id: TIMINGS, texto: "Pasar las diapositivas con sus tiempos".into(), si: self.s.use_timings }],
            vec![Control::Boton { id: CUSTOM, texto: "Presentaciones personalizadas…".into() }, Control::Boton { id: REHEARSE, texto: "Ensayar los tiempos".into() }],
        ]
    }
    fn tocar(&mut self, app: &mut App, d: &mut Dialogo, a: Act) {
        match a {
            Act::Elegir(RANGE, 0) => self.s.range = ShowRange::All,
            Act::Elegir(RANGE, 1) => {
                self.s.range = ShowRange::From(0);
                d.foco = FROM;
            }
            Act::Elegir(RANGE, k) if (k as usize) < self.s.custom.len() + 2 => self.s.range = ShowRange::Custom(k as usize - 2),
            Act::Marcar(LOOP) => self.s.looping = !self.s.looping,
            Act::Marcar(TIMINGS) => self.s.use_timings = !self.s.use_timings,
            Act::Boton(CUSTOM) => {
                let campos = self.s.custom.first().map(|c| vec![(NAME, c.name.clone()), (SLIDES, format_slides(&c.slides))]).unwrap_or_default();
                d.encima(Box::new(CustomDialog { s: self.s.clone(), n: self.n, sel: 0 }), campos, LIST);
            }
            Act::Boton(REHEARSE) => {
                if let Err(e) = self.aceptar(app, d) {
                    d.nota = Some(e);
                    return;
                }
                d.cerrar = true;
                app.start_rehearsal_later();
            }
            _ => {}
        }
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        if let ShowRange::From(_) = self.s.range {
            let k = numero(d.texto(FROM)).filter(|x| *x >= 1. && *x <= self.n as f64).ok_or_else(|| trf!("escribe un número de diapositiva entre 1 y {}", self.n))?;
            self.s.range = ShowRange::From(k as usize - 1);
        }
        app.save_show_settings(&self.s)
    }
    fn recibir(&mut self, _app: &mut App, _d: &mut Dialogo, x: Box<dyn std::any::Any>) {
        // The custom shows were edited on top: keep them, and the choice if it is still there.
        if let Ok(c) = x.downcast::<Vec<CustomShow>>() {
            self.s.custom = *c;
            if let ShowRange::Custom(k) = self.s.range {
                if k >= self.s.custom.len() {
                    self.s.range = ShowRange::All;
                }
            }
        }
    }
}

struct CustomDialog {
    s: ShowSettings,
    n: usize,
    sel: usize,
}
impl CustomDialog {
    fn fields(&self, d: &mut Dialogo) {
        let (n, v) = self.s.custom.get(self.sel).map_or((String::new(), String::new()), |c| (c.name.clone(), format_slides(&c.slides)));
        d.poner(NAME, &n);
        d.poner(SLIDES, &v);
    }
    /// What is typed, as a custom show.
    fn typed(&self, d: &Dialogo) -> Result<CustomShow, String> {
        let name = d.texto(NAME).trim().to_string();
        if name.is_empty() {
            return Err("escribe un nombre".into());
        }
        Ok(CustomShow { name, slides: parse_slides(d.texto(SLIDES), self.n)? })
    }
    fn save(&mut self, app: &mut App, d: &mut Dialogo) {
        match app.save_show_settings(&self.s) {
            Ok(()) => d.devolver = Some(Box::new(self.s.custom.clone())),
            Err(e) => d.nota = Some(e),
        }
    }
}
impl Contenido for CustomDialog {
    fn titulo(&self) -> String {
        "Presentaciones personalizadas".into()
    }
    fn ancho(&self) -> f32 {
        540.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let mut v = vec![];
        if self.s.custom.is_empty() {
            v.push(vec![Control::Tenue("Todavía no hay ninguna. Escribe un nombre y sus diapositivas y pulsa «Nueva».".into())]);
        } else {
            let opciones = self.s.custom.iter().map(|c| format!("{}  ({})", c.name, format_slides(&c.slides))).collect();
            v.push(vec![Control::Lista { id: LIST, ancho: 500., filas: 6, opciones, elegida: self.sel.min(self.s.custom.len() - 1) }]);
        }
        v.push(vec![Control::Rotulo("Nombre".into()), Control::Campo { id: NAME, ancho: 300. }]);
        v.push(vec![Control::Rotulo("Diapositivas".into()), Control::Campo { id: SLIDES, ancho: 300. }]);
        v.push(vec![Control::Tenue(trf!("Números del 1 al {}, por ejemplo 1, 3, 5-7", self.n))]);
        let mut b = vec![Control::Boton { id: NEW, texto: "Nueva".into() }];
        if !self.s.custom.is_empty() {
            b.extend([Control::Boton { id: SAVE, texto: "Guardar cambios".into() }, Control::Boton { id: REMOVE, texto: "Quitar".into() }, Control::Boton { id: PRESENT, texto: "Presentar".into() }]);
        }
        v.push(b);
        v
    }
    fn boton(&self) -> Option<&'static str> {
        None
    }
    fn tocar(&mut self, app: &mut App, d: &mut Dialogo, a: Act) {
        match a {
            Act::Elegir(LIST, k) if (k as usize) < self.s.custom.len() => {
                self.sel = k as usize;
                self.fields(d);
            }
            Act::Boton(NEW) => match self.typed(d) {
                Ok(c) => {
                    self.s.custom.push(c);
                    self.sel = self.s.custom.len() - 1;
                    self.save(app, d);
                }
                Err(e) => d.nota = Some(e),
            },
            Act::Boton(SAVE) if self.sel < self.s.custom.len() => match self.typed(d) {
                Ok(c) => {
                    self.s.custom[self.sel] = c;
                    self.save(app, d);
                }
                Err(e) => d.nota = Some(e),
            },
            Act::Boton(REMOVE) if self.sel < self.s.custom.len() => {
                self.s.custom.remove(self.sel);
                // The show presented by default moves with the list.
                self.s.range = match self.s.range {
                    ShowRange::Custom(k) if k == self.sel => ShowRange::All,
                    ShowRange::Custom(k) if k > self.sel => ShowRange::Custom(k - 1),
                    r => r,
                };
                self.sel = self.sel.min(self.s.custom.len().saturating_sub(1));
                self.save(app, d);
                self.fields(d);
            }
            Act::Boton(PRESENT) => {
                let Some(c) = self.s.custom.get(self.sel) else { return };
                d.cerrar = true;
                app.start_custom_show(Some(c.slides.clone()));
            }
            _ => {}
        }
    }
    fn aceptar(&mut self, _app: &mut App, _d: &mut Dialogo) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
