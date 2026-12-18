//! Header and footer dialog (Insert > Header and Footer…): date, slide number and footer text,
//! on the slide in view or on all, and not on title slides if asked.
use super::super::dialogo::{Act, Contenido, Control, Dialogo};
use super::*;
use presentacion::edicion::{fecha_de_hoy, FechaPie, Pie};

const FECHA: u8 = 10;
const AUTO: u8 = 11;
const FIJA: u8 = 12;
const NUMERO: u8 = 13;
const PIE: u8 = 14;
const TEXTO: u8 = 15;
const PORTADA: u8 = 16;
const ESTA: u8 = 17;

struct DialogoPie {
    fecha: bool,
    auto: bool,
    numero: bool,
    pie: bool,
    sin_portada: bool,
}

impl App {
    pub(super) fn abrir_pie(&mut self) {
        if let Err(e) = self.preparar_laminas() {
            self.anotar(e);
            return;
        }
        let Some(v) = self.laminas() else { return };
        let i = v.actual;
        let Some(e) = v.editor.as_mut() else { return };
        let p = e.pie(i);
        let portada = e.es_portada(i);
        let fija = match &p.fecha {
            Some(FechaPie::Fija(s)) => s.clone(),
            _ => fecha_de_hoy(),
        };
        let d = DialogoPie { fecha: p.fecha.is_some(), auto: !matches!(p.fecha, Some(FechaPie::Fija(_))), numero: p.numero, pie: p.texto.is_some(), sin_portada: !portada };
        self.abrir_dialogo(Box::new(d), vec![(FIJA, fija), (TEXTO, p.texto.unwrap_or_default())], FECHA);
    }
}

impl DialogoPie {
    fn pie(&self, d: &Dialogo) -> Pie {
        let fecha = self.fecha.then(|| if self.auto { FechaPie::Auto } else { FechaPie::Fija(d.texto(FIJA).to_string()) });
        let texto = Some(d.texto(TEXTO).trim().to_string()).filter(|s| self.pie && !s.is_empty());
        Pie { fecha, numero: self.numero, texto }
    }
    /// Puts it on the slide in view or on every slide.
    fn poner(&self, app: &mut App, d: &Dialogo, todas: bool) -> Result<(), String> {
        let p = self.pie(d);
        let sin_portada = self.sin_portada;
        app.en_laminas(|v, _| {
            let lista: Vec<usize> = if todas { (0..v.num()).collect() } else { vec![v.actual] };
            v.editor.as_mut().ok_or("no se puede editar")?.poner_pie(&lista, &p, sin_portada && todas)
        })
        .ok_or_else(|| app.pestanas.get(app.actual).and_then(|p| p.nota.clone()).unwrap_or_default())
    }
}

impl Contenido for DialogoPie {
    fn titulo(&self) -> String {
        "Encabezado y pie de página".into()
    }
    fn ancho(&self) -> f32 {
        470.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let casilla = |id, s: &str, si| Control::Casilla { id, texto: s.into(), si };
        let mut v = vec![vec![casilla(FECHA, "Fecha", self.fecha)]];
        if self.fecha {
            v.push(vec![Control::Rotulo("    ".into()), casilla(AUTO, "Se actualiza sola", self.auto)]);
            if !self.auto {
                v.push(vec![Control::Rotulo("    ".into()), Control::Campo { id: FIJA, ancho: 260. }]);
            }
        }
        v.push(vec![casilla(NUMERO, "Número de diapositiva", self.numero)]);
        v.push(vec![casilla(PIE, "Pie de página", self.pie)]);
        if self.pie {
            v.push(vec![Control::Rotulo("    ".into()), Control::Campo { id: TEXTO, ancho: 360. }]);
        }
        v.push(vec![casilla(PORTADA, "No mostrar en la diapositiva de título", self.sin_portada)]);
        v.push(vec![Control::Boton { id: ESTA, texto: "Aplicar solo a esta".into() }]);
        v
    }
    fn boton(&self) -> Option<&'static str> {
        Some("Aplicar a todas")
    }
    fn tocar(&mut self, app: &mut App, d: &mut Dialogo, a: Act) {
        match a {
            Act::Marcar(FECHA) => self.fecha = !self.fecha,
            Act::Marcar(AUTO) => self.auto = !self.auto,
            Act::Marcar(NUMERO) => self.numero = !self.numero,
            Act::Marcar(PIE) => {
                self.pie = !self.pie;
                d.foco = if self.pie { TEXTO } else { PIE };
            }
            Act::Marcar(PORTADA) => self.sin_portada = !self.sin_portada,
            Act::Boton(ESTA) => match self.poner(app, d, false) {
                Ok(()) => d.cerrar = true,
                Err(e) => d.nota = Some(e),
            },
            _ => {}
        }
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        self.poner(app, d, true)
    }
}
