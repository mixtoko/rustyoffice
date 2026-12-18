//! Edit a chart: type, data, titles, legend and series colours.
use super::*;
use ::hoja::editar_grafico::{datos_de, tipo_de, CambioGrafico};
use ::hoja::objetos::GRAFICOS;
use ::hoja::{Contenido as Objeto, Rango};
use ooxml::grafico::Pos;

const LEYENDAS: [(&str, Option<Pos>); 5] = [("Sin leyenda", None), ("Abajo", Some(Pos::Abajo)), ("Arriba", Some(Pos::Arriba)), ("Izquierda", Some(Pos::Izquierda)), ("Derecha", Some(Pos::Derecha))];
const MAX_SERIES: usize = 12;

const DATOS: u8 = 1;
const TITULO: u8 = 2;
const EJE_X: u8 = 3;
const EJE_Y: u8 = 4;

struct EditarGrafico {
    hoja: usize,
    objeto: usize,
    tipo: usize,
    tipo0: usize,
    leyenda: usize,
    leyenda0: usize,
    series: Vec<(String, u32)>,
    colores0: Vec<u32>,
    campos0: Vec<(u8, String)>,
}

/// `Hoja!A1:B2`, or `A1:B2` if it is the same sheet.
fn texto_datos(d: &Option<(Option<String>, Rango)>) -> String {
    match d {
        Some((Some(h), r)) => format!("{}!{}", ::hoja::funciones::citar_hoja(h), r.a1()),
        Some((None, r)) => r.a1(),
        None => String::new(),
    }
}
fn leer_datos(s: &str) -> Result<(Option<String>, Rango), String> {
    let t = s.trim().trim_start_matches('=').replace('$', "");
    let (h, r) = match t.rsplit_once('!') {
        Some((h, r)) => (Some(h.trim().trim_matches('\'').replace("''", "'")), r.to_string()),
        None => (None, t.clone()),
    };
    let r = Rango::leer(&r.to_uppercase()).ok_or("Escribe los datos como A1:C10 o Hoja2!A1:C10")?;
    Ok((h, r))
}

impl App {
    /// Entries of the menu of a sheet object.
    pub(in super::super) fn opciones_objeto(&mut self, i: usize) -> Vec<barra::Opcion> {
        let grafico = self.vista_hoja().and_then(|v| v.hoja()).is_some_and(|h| h.objetos.get(i).is_some_and(|o| matches!(o.contenido, Objeto::Grafico(_))));
        if grafico {
            vec![op("Editar gráfico…", "", Accion::Dialogo(Act::Abrir(Abre::Grafico)))]
        } else {
            vec![]
        }
    }
    pub(in super::super) fn abrir_grafico(&mut self) {
        if !self.poder_editar() {
            return;
        }
        let Some(v) = self.vista_hoja() else { return };
        let Some(h) = v.hoja() else { return };
        let Some(k) = v.elegido else { return self.avisar("Elige antes un gráfico pulsando en él") };
        let Some(Objeto::Grafico(g)) = h.objetos.get(k).map(|o| &o.contenido) else { return self.avisar("Elige antes un gráfico pulsando en él") };
        if h.protegida {
            return self.avisar("La hoja está protegida");
        }
        let tipo = tipo_de(g);
        let leyenda = LEYENDAS.iter().position(|x| x.1 == g.leyenda).unwrap_or(0);
        let series: Vec<(String, u32)> = g
            .grupos
            .iter()
            .flat_map(|x| &x.series)
            .enumerate()
            .take(MAX_SERIES)
            .map(|(i, s)| (if s.nombre.is_empty() { trf!("Serie {}", i + 1) } else { s.nombre.clone() }, s.color.unwrap_or(g.colores.get(i % g.colores.len().max(1)).copied().unwrap_or(0x4472C4))))
            .collect();
        let campos = vec![
            // From the same sheet, without its name.
            (DATOS, texto_datos(&datos_de(g).map(|(n, r)| (n.filter(|n| !n.eq_ignore_ascii_case(&h.nombre)), r)))),
            (TITULO, g.titulo.clone().unwrap_or_default()),
            (EJE_X, g.titulo_cat.clone().unwrap_or_default()),
            (EJE_Y, g.titulo_val.clone().unwrap_or_default()),
        ];
        let d = EditarGrafico { hoja: v.idx, objeto: k, tipo, tipo0: tipo, leyenda, leyenda0: leyenda, colores0: series.iter().map(|x| x.1).collect(), series, campos0: campos.clone() };
        self.abrir_dialogo(Box::new(d), campos, TITULO);
    }
}

impl Contenido for EditarGrafico {
    fn titulo(&self) -> String {
        "Editar gráfico".into()
    }
    fn ancho(&self) -> f32 {
        520.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let rot = |s: &str| Control::Rotulo(s.into());
        let campo = |id: u8| Control::Campo { id, ancho: 330. };
        let mut f = vec![
            vec![rot("Tipo      "), Control::Desplegable { id: 10, ancho: 180., opciones: GRAFICOS.iter().map(|s| s.to_string()).collect(), elegida: self.tipo }],
            vec![rot("Datos     "), campo(DATOS)],
            vec![rot("Título    "), campo(TITULO)],
        ];
        if self.tipo != 4 {
            f.push(vec![rot("Eje X     "), campo(EJE_X)]);
            f.push(vec![rot("Eje Y     "), campo(EJE_Y)]);
        }
        f.push(vec![rot("Leyenda "), Control::Desplegable { id: 11, ancho: 180., opciones: LEYENDAS.iter().map(|x| x.0.to_string()).collect(), elegida: self.leyenda }]);
        if self.tipo != 4 && !self.series.is_empty() {
            f.push(vec![Control::Tenue("Colores de las series".into())]);
            for par in self.series.chunks(2).enumerate() {
                let mut v = vec![];
                for (j, (n, c)) in par.1.iter().enumerate() {
                    let i = par.0 * 2 + j;
                    let n: String = n.chars().take(22).collect();
                    v.push(Control::Color { id: 20 + i as u8, color: Some(*c) });
                    v.push(Control::Rotulo(format!("{n:<24}")));
                }
                f.push(v);
            }
        }
        f
    }
    fn tocar(&mut self, _: &mut App, _: &mut Dialogo, a: Act) {
        match a {
            Act::Elegir(10, i) => self.tipo = i as usize % GRAFICOS.len(),
            Act::Elegir(11, i) => self.leyenda = i as usize % LEYENDAS.len(),
            Act::Color(k @ 20..=40, Some(c)) => {
                if let Some(s) = self.series.get_mut((k - 20) as usize) {
                    s.1 = c;
                }
            }
            _ => {}
        }
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let cambia = |id: u8| self.campos0.iter().find(|x| x.0 == id).is_none_or(|x| x.1.trim() != d.texto(id).trim());
        let mut c = CambioGrafico::default();
        if self.tipo != self.tipo0 {
            c.tipo = Some(self.tipo);
        }
        if cambia(DATOS) {
            c.datos = Some(leer_datos(d.texto(DATOS))?);
        }
        for (id, x) in [(TITULO, &mut c.titulo), (EJE_X, &mut c.eje_x), (EJE_Y, &mut c.eje_y)] {
            if cambia(id) || c.datos.is_some() || c.tipo.is_some() {
                *x = Some(d.texto(id).trim().to_string());
            }
        }
        if self.leyenda != self.leyenda0 || c.datos.is_some() || c.tipo.is_some() {
            c.leyenda = Some(LEYENDAS[self.leyenda].1);
        }
        // Once rebuilt, each series goes back to its usual colour except the ones that were changed.
        c.colores = self.series.iter().enumerate().filter(|(i, s)| self.colores0.get(*i) != Some(&s.1)).map(|(i, s)| (i, s.1)).collect();
        let (hoja, k) = (self.hoja, self.objeto);
        app.editar(|e, w| e.editar_grafico(&mut w.libro, hoja, k, c)).ok_or_else(|| condicional::nota(app))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn datos_escritos() {
        assert_eq!(leer_datos("a1:c5").unwrap(), (None, Rango::leer("A1:C5").unwrap()));
        assert_eq!(leer_datos("'Mis datos'!$A$1:$B$9").unwrap(), (Some("Mis datos".into()), Rango::leer("A1:B9").unwrap()));
        assert!(leer_datos("hola").is_err());
        assert_eq!(texto_datos(&Some((Some("Mis datos".into()), Rango::leer("A1:B9").unwrap()))), "'Mis datos'!A1:B9");
    }
}
