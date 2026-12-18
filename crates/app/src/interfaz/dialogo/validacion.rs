//! Validación de datos: el diálogo, la flecha de las listas, el mensaje de entrada
//! y el aviso al escribir un valor que no vale.
use super::*;
use ::hoja::funciones::{a_espanol, a_ingles};
use ::hoja::validacion::{Aviso, Clase, Validacion};
use ::hoja::Rango;
use ooxml::formato::Formato as Codigo;

const PAGINAS: [&str; 3] = ["Criterio", "Mensaje de entrada", "Mensaje de error"];
const CLASES: [(&str, Clase); 8] = [
    ("Cualquier valor", Clase::Cualquiera),
    ("Número entero", Clase::Entero),
    ("Número decimal", Clase::Decimal),
    ("Lista", Clase::Lista),
    ("Fecha", Clase::Fecha),
    ("Hora", Clase::Hora),
    ("Longitud del texto", Clase::Longitud),
    ("Fórmula propia", Clase::Propia),
];
const OPERADORES: [(&str, &str); 8] = [
    ("entre", "between"),
    ("no entre", "notBetween"),
    ("igual a", "equal"),
    ("distinto de", "notEqual"),
    ("mayor que", "greaterThan"),
    ("menor que", "lessThan"),
    ("mayor o igual que", "greaterThanOrEqual"),
    ("menor o igual que", "lessThanOrEqual"),
];
const AVISOS: [(&str, Aviso); 3] = [("Detener", Aviso::Detener), ("Advertencia", Aviso::Advertir), ("Información", Aviso::Informar)];

const V1: u8 = 1;
const V2: u8 = 2;
const ORIGEN: u8 = 3;
const TIT_ENTRADA: u8 = 4;
const MSG_ENTRADA: u8 = 5;
const TIT_ERROR: u8 = 6;
const MSG_ERROR: u8 = 7;

struct Validar {
    hoja: usize,
    rango: Rango,
    pagina: usize,
    clase: usize,
    op: usize,
    blanco: bool,
    flecha: bool,
    entrada: bool,
    error: bool,
    aviso: usize,
    f1904: bool,
    /// Ya había una: se puede quitar.
    habia: bool,
}

fn codigo_de(c: Clase) -> &'static str {
    match c {
        Clase::Fecha => "dd/mm/yyyy",
        Clase::Hora => "hh:mm:ss",
        _ => "General",
    }
}
/// Un límite tal como se escribe: número, fecha u hora en español, o fórmula.
fn mostrar(f: &str, c: Clase, f1904: bool) -> String {
    if f.is_empty() {
        return String::new();
    }
    match f.trim().parse::<f64>() {
        Ok(n) if matches!(c, Clase::Fecha | Clase::Hora) => Codigo::analizar(codigo_de(c)).numero(n, f1904).texto,
        Ok(n) => crate::regional::decimal(n.to_string()),
        Err(_) => format!("={}", a_espanol(f)),
    }
}
fn leer_limite(s: &str, f1904: bool) -> Result<String, String> {
    let t = s.trim();
    if t.is_empty() {
        return Err("Falta un valor".into());
    }
    if let Some(f) = t.strip_prefix('=') {
        let f = a_ingles(f)?;
        ::hoja::evaluar::compilar(&f).ok_or("Esa fórmula no se entiende")?;
        return Ok(f);
    }
    let hoy = ::hoja::evaluar::hoy(f1904);
    ::hoja::entrada::numero(t, hoy, f1904).map(|x| x.0.to_string()).ok_or_else(|| trf!("«{}» no es un número, una fecha ni una hora", t))
}
/// Origen de la lista: valores separados por punto y coma, o un rango con =.
fn mostrar_origen(f: &str) -> String {
    match f.trim().strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        Some(t) => t.replace("\"\"", "\"").split(',').map(str::trim).collect::<Vec<_>>().join(&::ooxml::regional::actual().separador.to_string()),
        None if f.is_empty() => String::new(),
        None => format!("={}", a_espanol(f)),
    }
}
fn leer_origen(s: &str) -> Result<String, String> {
    let t = s.trim();
    if let Some(f) = t.strip_prefix('=') {
        return a_ingles(f);
    }
    // `;` always; `,` too where it separates arguments.
    let sep = ::ooxml::regional::actual().separador;
    let v: Vec<&str> = t.split([';', sep]).map(str::trim).filter(|x| !x.is_empty()).collect();
    if v.is_empty() {
        return Err("Escribe los valores separados por punto y coma, o un rango como =$A$1:$A$9".into());
    }
    let s = format!("\"{}\"", v.join(",").replace('"', "\"\""));
    if s.len() > 257 {
        return Err("La lista escrita no puede pasar de 255 caracteres: usa un rango".into());
    }
    Ok(s)
}

impl App {
    pub(in super::super) fn abrir_validacion(&mut self) {
        if !self.poder_editar() || !self.confirmar_celda(0, 0) {
            return;
        }
        let Some((hoja, rango, (f, c))) = self.activa() else { return };
        let Some(v) = self.vista_hoja() else { return };
        let Some(h) = v.hoja() else { return };
        if h.protegida {
            return self.avisar("La hoja está protegida");
        }
        let f1904 = v.libro.f1904;
        let x = h.validacion(f, c).cloned();
        let habia = x.is_some();
        let x = x.unwrap_or(Validacion { en_blanco: true, desplegable: true, ..Default::default() });
        let clase = CLASES.iter().position(|k| k.1 == x.clase).unwrap_or(0);
        let op = OPERADORES.iter().position(|k| k.1 == x.operador).unwrap_or(0);
        let (te, me) = x.entrada.clone().unwrap_or_default();
        let (tr, mr) = x.error.clone().unwrap_or_default();
        let d = Validar {
            hoja,
            rango,
            pagina: 0,
            clase,
            op,
            blanco: x.en_blanco,
            flecha: x.desplegable,
            entrada: x.entrada.is_some(),
            error: !habia || x.error.is_some() || x.clase != Clase::Cualquiera,
            aviso: AVISOS.iter().position(|k| k.1 == x.aviso).unwrap_or(0),
            f1904,
            habia,
        };
        let (v1, v2) = if x.clase == Clase::Lista { (String::new(), String::new()) } else { (mostrar(&x.f1, x.clase, f1904), mostrar(&x.f2, x.clase, f1904)) };
        let campos = vec![(V1, v1), (V2, v2), (ORIGEN, if x.clase == Clase::Lista { mostrar_origen(&x.f1) } else { String::new() }), (TIT_ENTRADA, te), (MSG_ENTRADA, me), (TIT_ERROR, tr), (MSG_ERROR, mr)];
        self.abrir_dialogo(Box::new(d), campos, 10);
    }
}

impl Contenido for Validar {
    fn titulo(&self) -> String {
        "Validación de datos".into()
    }
    fn ancho(&self) -> f32 {
        540.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let rot = |s: &str| Control::Rotulo(s.into());
        let lista = |id: u8, ancho: f32, v: Vec<&str>, e: usize| Control::Desplegable { id, ancho, opciones: v.into_iter().map(String::from).collect(), elegida: e };
        let caja = |id: u8, s: &str, si: bool| Control::Casilla { id, texto: s.into(), si };
        let mut f = vec![vec![Control::Pestanas { id: 0, opciones: PAGINAS.to_vec(), elegida: self.pagina }]];
        match self.pagina {
            0 => {
                let clase = CLASES[self.clase].1;
                f.push(vec![rot("Permitir"), lista(10, 200., CLASES.iter().map(|x| x.0).collect(), self.clase), caja(12, "Dejar en blanco", self.blanco)]);
                match clase {
                    Clase::Cualquiera => f.push(vec![Control::Tenue("Se puede escribir cualquier cosa.".into())]),
                    Clase::Lista => {
                        f.push(vec![rot("Origen"), Control::Campo { id: ORIGEN, ancho: 380. }]);
                        f.push(vec![Control::Tenue("Valores separados por punto y coma, o un rango como =$A$1:$A$9".into())]);
                        f.push(vec![caja(13, "Flecha para desplegar la lista en la celda", self.flecha)]);
                    }
                    Clase::Propia => {
                        f.push(vec![rot("Fórmula"), Control::Campo { id: V1, ancho: 380. }]);
                        f.push(vec![Control::Tenue("Debe dar VERDADERO; como si fuera la de la primera celda".into())]);
                    }
                    _ => {
                        f.push(vec![rot("Datos"), lista(11, 200., OPERADORES.iter().map(|x| x.0).collect(), self.op)]);
                        let (a, b) = if self.op < 2 { ("Mínimo", Some("Máximo")) } else { ("Valor", None) };
                        let mut v = vec![rot(a), Control::Campo { id: V1, ancho: 140. }];
                        if let Some(b) = b {
                            v.extend([rot(b), Control::Campo { id: V2, ancho: 140. }]);
                        }
                        f.push(v);
                        let ayuda = match clase {
                            Clase::Fecha => "Fechas como 31/12/2025, o una fórmula como =HOY()",
                            Clase::Hora => "Horas como 9:30",
                            Clase::Longitud => "Número de caracteres",
                            _ => "Números, o una fórmula que empiece por =",
                        };
                        f.push(vec![Control::Tenue(ayuda.into())]);
                    }
                }
            }
            1 => {
                f.push(vec![caja(14, "Mostrar este mensaje al elegir la celda", self.entrada)]);
                f.push(vec![rot("Título "), Control::Campo { id: TIT_ENTRADA, ancho: 400. }]);
                f.push(vec![rot("Mensaje"), Control::Campo { id: MSG_ENTRADA, ancho: 400. }]);
            }
            _ => {
                f.push(vec![caja(15, "Avisar al escribir un valor que no vale", self.error)]);
                f.push(vec![rot("Estilo "), lista(16, 160., AVISOS.iter().map(|x| x.0).collect(), self.aviso)]);
                f.push(vec![rot("Título "), Control::Campo { id: TIT_ERROR, ancho: 400. }]);
                f.push(vec![rot("Mensaje"), Control::Campo { id: MSG_ERROR, ancho: 400. }]);
                f.push(vec![Control::Tenue(
                    match AVISOS[self.aviso].1 {
                        Aviso::Detener => "No deja escribirlo.",
                        Aviso::Advertir => "Pregunta si se quiere dejar así.",
                        Aviso::Informar => "Solo lo dice; se puede dejar o cancelar.",
                    }
                    .into(),
                )]);
            }
        }
        if self.habia {
            f.push(vec![Control::Boton { id: 20, texto: "Quitar la validación".into() }]);
        }
        f
    }
    fn tocar(&mut self, app: &mut App, d: &mut Dialogo, a: Act) {
        match a {
            Act::Elegir(0, i) => self.pagina = i as usize % PAGINAS.len(),
            Act::Elegir(10, i) => self.clase = i as usize % CLASES.len(),
            Act::Elegir(11, i) => self.op = i as usize % OPERADORES.len(),
            Act::Marcar(12) => self.blanco = !self.blanco,
            Act::Marcar(13) => self.flecha = !self.flecha,
            Act::Marcar(14) => self.entrada = !self.entrada,
            Act::Marcar(15) => self.error = !self.error,
            Act::Elegir(16, i) => self.aviso = i as usize % AVISOS.len(),
            Act::Boton(20) => {
                let (hoja, r) = (self.hoja, self.rango);
                match app.editar(|e, w| e.validar(&mut w.libro, hoja, r, None)) {
                    Some(()) => d.cerrar = true,
                    None => d.nota = Some(condicional::nota(app)),
                }
            }
            _ => {}
        }
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let clase = CLASES[self.clase].1;
        let t = |id: u8| d.texto(id).to_string();
        let mut v = Validacion { clase, en_blanco: self.blanco, desplegable: self.flecha, aviso: AVISOS[self.aviso].1, ..Default::default() };
        match clase {
            Clase::Cualquiera => {}
            Clase::Lista => v.f1 = leer_origen(&t(ORIGEN))?,
            Clase::Propia => {
                let f = t(V1);
                if f.trim().is_empty() {
                    return Err("Escribe la fórmula".into());
                }
                let f = a_ingles(f.trim().trim_start_matches('='))?;
                ::hoja::evaluar::compilar(&f).ok_or("Esa fórmula no se entiende")?;
                v.f1 = f;
            }
            _ => {
                v.operador = OPERADORES[self.op].1.into();
                v.f1 = leer_limite(&t(V1), self.f1904)?;
                if self.op < 2 {
                    v.f2 = leer_limite(&t(V2), self.f1904)?;
                }
            }
        }
        let corta = |s: String| s.chars().take(255).collect::<String>();
        if self.entrada {
            v.entrada = Some((corta(t(TIT_ENTRADA)), corta(t(MSG_ENTRADA))));
        }
        if self.error && clase != Clase::Cualquiera {
            v.error = Some((corta(t(TIT_ERROR)), corta(t(MSG_ERROR))));
        }
        let (hoja, r) = (self.hoja, self.rango);
        let quitar = clase == Clase::Cualquiera && v.entrada.is_none();
        app.editar(|e, w| e.validar(&mut w.libro, hoja, r, (!quitar).then_some(v))).ok_or_else(|| condicional::nota(app))
    }
}

/// Aviso tras escribir un valor que no vale.
struct Mensaje {
    titulo: String,
    texto: String,
    aviso: Aviso,
}
impl Contenido for Mensaje {
    fn titulo(&self) -> String {
        self.titulo.clone()
    }
    fn ancho(&self) -> f32 {
        440.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let mut v: Vec<Vec<Control>> = self.texto.lines().take(8).map(|l| vec![Control::Rotulo(l.chars().take(70).collect())]).collect();
        if self.aviso == Aviso::Advertir {
            v.push(vec![Control::Rotulo("¿Quieres dejarlo así?".into())]);
        }
        v
    }
    fn boton(&self) -> Option<&'static str> {
        Some(match self.aviso {
            Aviso::Detener => "Reintentar",
            Aviso::Advertir => "Sí",
            Aviso::Informar => "Aceptar",
        })
    }
    fn aceptar(&mut self, _: &mut App, _: &mut Dialogo) -> Result<(), String> {
        Ok(())
    }
    fn cancelar(&mut self, app: &mut App, _: &mut Dialogo) {
        match self.aviso {
            // Se deja de escribir y la celda queda como estaba.
            Aviso::Detener => {
                if let Some(p) = app.pestanas.get_mut(app.actual) {
                    p.celda = None;
                }
            }
            _ => {
                let Some(p) = app.pestanas.get_mut(app.actual) else { return };
                let (Vista::Hoja(v), Some(e)) = (&mut p.vista, &mut p.editor) else { return };
                let antes = v.nombres();
                if let Some((i, r)) = e.anular(&mut v.libro) {
                    v.tras_editar(&antes);
                    v.ir_a_hoja(i);
                    v.ir_a_celda(r.f0, r.c0);
                }
            }
        }
    }
}

impl App {
    /// Tras escribir una celda: si su validación no lo admite, avisa. Falso si hay que seguir escribiendo.
    pub(in super::super) fn validar_escrito(&mut self, hoja: usize, f: u32, c: u32) -> bool {
        let Some(v) = self.vista_hoja() else { return true };
        let Some(h) = v.libro.hojas.get(hoja).cloned() else { return true };
        let Some(x) = h.validacion(f, c) else { return true };
        let valor = ::hoja::evaluar::valor_celda(&v.libro, &h, f, c);
        // Sin aviso de error, Excel también deja escribir cualquier cosa.
        if x.clase == Clase::Cualquiera || x.error.is_none() || x.cumple(&v.libro, &h, (f, c), &valor) {
            return true;
        }
        let (titulo, texto) = x.error.clone().unwrap_or_default();
        let titulo = if titulo.trim().is_empty() { "Valor no válido".to_string() } else { titulo };
        let texto = if texto.trim().is_empty() { "El valor no cumple la validación de esta celda.".to_string() } else { texto };
        let aviso = x.aviso;
        if aviso == Aviso::Detener {
            let Some(p) = self.pestanas.get_mut(self.actual) else { return true };
            let (Vista::Hoja(v), Some(e)) = (&mut p.vista, &mut p.editor) else { return true };
            let antes = v.nombres();
            e.anular(&mut v.libro);
            v.tras_editar(&antes);
        }
        self.abrir_dialogo(Box::new(Mensaje { titulo, texto, aviso }), vec![], 0);
        aviso != Aviso::Detener
    }

    /// Flecha de la lista y mensaje de entrada de la celda activa.
    pub(in super::super) fn pintar_validacion(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        if self.menu.is_some() || self.dialogo.is_some() || self.filtro.is_some() || self.pregunta.is_some() {
            return;
        }
        let editando = self.pestanas.get(self.actual).is_some_and(|p| p.celda.is_some());
        let Some(v) = self.vista_hoja() else { return };
        let Some(h) = v.hoja() else { return };
        if h.validaciones.is_empty() {
            return;
        }
        let Some((_, (f, c))) = v.seleccion() else { return };
        let Some(x) = h.validacion(f, c) else { return };
        let caja = v.caja(h.combinada(f, c).unwrap_or(Rango::una(f, c)));
        let cuerpo = v.cuerpo();
        let fuera = caja[0] + caja[2] < cuerpo[0] || caja[1] + caja[3] < cuerpo[1] || caja[0] > cuerpo[0] + cuerpo[2] || caja[1] > cuerpo[1] + cuerpo[3];
        if fuera {
            return;
        }
        let (flecha, entrada) = (x.clase == Clase::Lista && x.desplegable, x.entrada.clone());
        if flecha && !editando {
            let s = caja[3].clamp(14., 22.);
            let q = [caja[0] + caja[2] + 1., caja[1] + caja[3] - s, s, s];
            o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.campo });
            o.extend(dibujo::marco(q[0], q[1], q[2], q[3], 1., t.linea));
            o.push(Orden::Poligono { puntos: vec![(q[0] + s / 2. - 4., q[1] + s / 2. - 2.), (q[0] + s / 2. + 4., q[1] + s / 2. - 2.), (q[0] + s / 2., q[1] + s / 2. + 3.)], color: t.texto });
            self.zonas.push((q, Accion::Dialogo(Act::Lista)));
        }
        if let Some((tit, msg)) = entrada.filter(|_| !editando) {
            let w = 240f32.min(aw - 20.);
            let mut lineas = vec![];
            if !tit.trim().is_empty() {
                lineas.push((tit, true));
            }
            lineas.extend(self.lineas(&msg, w - 20., TAM, 8).into_iter().map(|l| (l, false)));
            if lineas.is_empty() {
                return;
            }
            let hh = lineas.len() as f32 * 18. + 12.;
            let x0 = (caja[0] + 20.).min(aw - w - 4.).max(2.);
            let y0 = if caja[1] + caja[3] + 6. + hh < ah { caja[1] + caja[3] + 6. } else { (caja[1] - hh - 6.).max(2.) };
            o.push(Orden::Velo { x: x0 + 2., y: y0 + 3., w, h: hh, color: 0, alfa: 0.15 });
            o.push(Orden::Rect { x: x0, y: y0, w, h: hh, color: if self.oscuro { t.barra } else { 0xFFFFE1 } });
            o.extend(dibujo::marco(x0, y0, w, hh, 1., t.linea));
            for (i, (l, negrita)) in lineas.iter().enumerate() {
                let y = y0 + 15. + i as f32 * 18.;
                if *negrita {
                    let c = self.fuentes.buscar("Carlito", true, false);
                    let forma = self.fuentes.formar(&c, l);
                    o.push(Orden::Texto { x: x0 + 10., y: y + 4., tam: TAM, color: t.texto, forma, giro: 0. });
                } else {
                    self.recortado_crudo(o, l, x0 + 10., y, w - 16., TAM, t.texto);
                }
            }
        }
    }
    /// Abre la lista de la celda activa.
    pub(in super::super) fn desplegar_lista(&mut self) {
        let Some(v) = self.vista_hoja() else { return };
        let Some(h) = v.hoja() else { return };
        let Some((_, (f, c))) = v.seleccion() else { return };
        let Some(x) = h.validacion(f, c) else { return };
        let ops = x.opciones(&v.libro, &h);
        let caja = v.caja(h.combinada(f, c).unwrap_or(Rango::una(f, c)));
        if ops.is_empty() {
            return self.avisar("La lista de esta celda está vacía");
        }
        let v: Vec<barra::Opcion> = ops.into_iter().take(500).enumerate().map(|(k, s)| op(s, "", Accion::Dialogo(Act::Valor(k as u16)))).collect();
        self.abrir_menu(caja[0], caja[1] + caja[3] + 1., v);
    }
    /// Escribe en la celda activa el valor `k` de su lista.
    pub(in super::super) fn elegir_de_lista(&mut self, k: u16) {
        let Some((hoja, _, (f, c))) = self.activa() else { return };
        let Some(v) = self.vista_hoja() else { return };
        let Some(h) = v.hoja() else { return };
        let Some(s) = h.validacion(f, c).and_then(|x| x.opciones(&v.libro, &h).into_iter().nth(k as usize)) else { return };
        // Como texto tal cual: «1/2» de una lista no debe volverse fecha.
        let s = if ::hoja::entrada::numero(&s, 0., false).is_some() && s.parse::<f64>().is_err() && !s.contains(',') { format!("'{s}") } else { s };
        self.editar(|e, w| e.escribir(&mut w.libro, hoja, vec![(f, c, s)]));
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn origen_y_limites() {
        assert_eq!(leer_origen("sí; no ;quizá").unwrap(), "\"sí,no,quizá\"");
        assert_eq!(mostrar_origen("\"sí,no,quizá\""), "sí;no;quizá");
        assert_eq!(leer_origen("=$A$1:$A$3").unwrap(), "$A$1:$A$3");
        assert!(leer_origen(" ; ").is_err());
        assert_eq!(leer_limite("1,5", false).unwrap(), "1.5");
        assert_eq!(leer_limite("31/12/2025", false).unwrap(), "46022");
        assert_eq!(mostrar("46022", Clase::Fecha, false), "31/12/2025");
        assert_eq!(mostrar("10", Clase::Entero, false), "10");
        assert_eq!(mostrar("TODAY()", Clase::Fecha, false), "=HOY()");
        assert!(leer_limite("hola", false).is_err());
    }
}
