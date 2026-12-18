//! Paragraph options beyond the paragraph dialog: line spacing as text, and tab stops.
use documento::Interlinea;

/// Line spacing as the paragraph dialog shows it: «1,5», «14 pt» (exact) or «mín 14 pt».
pub(in crate::interfaz) fn texto_interlinea(i: Interlinea) -> String {
    let n = |v: f32| format!("{}", (v * 100.).round() / 100.).replace('.', ",");
    match i {
        Interlinea::Multiple(m) => n(m),
        Interlinea::Exacto(p) => format!("{} pt", n(p)),
        Interlinea::Minimo(p) => format!("{} {} pt", crate::idioma::tr("mín"), n(p)),
    }
}

/// Reads what [`texto_interlinea`] writes; also «≥ 14 pt» and «al menos 14 pt».
pub(in crate::interfaz) fn leer_interlinea(s: &str) -> Option<Interlinea> {
    let s = s.trim().to_lowercase();
    let minimo_es = ["mín", "min", "≥", ">=", "al menos", "at least", crate::idioma::tr("mín")];
    let (minimo, resto) = match minimo_es.iter().find(|p| s.starts_with(*p)) {
        Some(p) => (true, s[p.len()..].trim()),
        None => (false, s.as_str()),
    };
    let (pt, num) = match resto.strip_suffix("pt") {
        Some(r) => (true, r.trim()),
        None => (minimo, resto),
    };
    let v = num.replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.)?;
    Some(match (pt, minimo) {
        (false, _) => Interlinea::Multiple(v.clamp(0.5, 10.)),
        (true, false) => Interlinea::Exacto(v.clamp(1., 1500.)),
        (true, true) => Interlinea::Minimo(v.clamp(1., 1500.)),
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn interlineado_como_texto() {
        for i in [Interlinea::Multiple(1.15), Interlinea::Exacto(14.), Interlinea::Minimo(12.5)] {
            assert_eq!(leer_interlinea(&texto_interlinea(i)), Some(i));
        }
        assert_eq!(leer_interlinea("2"), Some(Interlinea::Multiple(2.)));
        assert_eq!(leer_interlinea("≥ 18pt"), Some(Interlinea::Minimo(18.)));
        assert_eq!(leer_interlinea("al menos 18"), Some(Interlinea::Minimo(18.)));
        assert_eq!(leer_interlinea("abc"), None);
        assert_eq!(leer_interlinea("-3"), None);
    }
}

use super::dialogo::{Dialogo, Para, Valor};
use super::*;
use documento::{Alin, Tabulador};

const ALINEAR: [&str; 4] = ["Izquierda", "Centro", "Derecha", "Decimal"];
const RELLENOS: [(&str, Option<char>); 4] = [("Ninguno", None), ("Puntos ......", Some('.')), ("Guiones ------", Some('-')), ("Raya ______", Some('_'))];

/// List options for the context menu, when the paragraph at the cursor is in a numbered list.
pub(in crate::interfaz) fn opciones_lista(e: &documento::edicion::Editor, s: documento::edicion::Seleccion) -> Vec<crate::interfaz::barra::Opcion> {
    let numerada = e.parrafo(s.1.p).is_some_and(|p| p.prop.num.is_some_and(|n| n.0 > 0) && p.marca.as_ref().is_some_and(|m| m.texto.chars().any(|c| c.is_alphanumeric())));
    if !numerada {
        return vec![];
    }
    let op = crate::interfaz::barra::op;
    vec![
        op("Reiniciar la numeración", "", Accion::Maq(Am::ReiniciarLista)),
        op("Seguir la numeración anterior", "", Accion::Maq(Am::SeguirLista)),
        op("Empezar la numeración en…", "", Accion::Maq(Am::EmpezarLista)),
    ]
}

impl App {
    pub(super) fn orden_lista(&mut self, a: Am) {
        match a {
            Am::ReiniciarLista => self.editar_word(|e, s| e.reiniciar_lista(s, Some(1))),
            Am::SeguirLista => self.editar_word(|e, s| e.reiniciar_lista(s, None)),
            _ => {
                let pestana = self.pestana_maq();
                let d = Dialogo::nuevo("Empezar la numeración en", Para::EmpezarLista, vec![("Número", Valor::Texto(Campo::nuevo("1")))], pestana);
                self.abrir_dlg_maq(d);
            }
        }
    }
    pub(super) fn aceptar_empezar_lista(&mut self, d: &Dialogo) -> Result<(), String> {
        let n = d.texto(0).trim().parse::<u32>().ok().filter(|n| *n <= 99_999).ok_or("El número va de 0 a 99999")?;
        self.editar_word(|e, s| e.reiniciar_lista(s, Some(n)));
        Ok(())
    }

    /// The tab stops dialog of the paragraph at the cursor: adds or changes one stop.
    pub(super) fn dialogo_tabuladores(&mut self) {
        if let Err(e) = self.preparar_word() {
            return self.anotar(e);
        }
        let tabs = match self.vista() {
            Some(Vista::Word(v)) => v.seleccion_actual().and_then(|s| v.editor().and_then(|e| e.parrafo(s.1.p)).map(|p| p.prop.tabs.clone())),
            _ => None,
        };
        let Some(tabs) = tabs else { return self.anotar("Pon el cursor en el texto del documento") };
        let hay = if tabs.is_empty() { crate::idioma::tr("ninguna").to_string() } else { tabs.iter().map(|t| format!("{} cm", cm(t.pos))).collect::<Vec<_>>().join(" · ") };
        let campos = vec![
            ("Posición (cm)", Valor::Texto(Campo::nuevo(""))),
            ("Alineación", Valor::Elige(0, ALINEAR.iter().map(|s| s.to_string()).collect())),
            ("Relleno", Valor::Elige(0, RELLENOS.iter().map(|s| s.0.to_string()).collect())),
            ("Quitar las que hay", Valor::Si(false)),
        ];
        let pestana = self.pestana_maq();
        let mut d = Dialogo::nuevo("Tabulaciones", Para::Tabulaciones(tabs), campos, pestana);
        d.titulo = format!("{} ({}: {hay})", crate::idioma::tr("Tabulaciones"), crate::idioma::tr("hay"));
        self.abrir_dlg_maq(d);
    }

    pub(super) fn aceptar_tabuladores(&mut self, d: &Dialogo) -> Result<(), String> {
        let Para::Tabulaciones(antes) = &d.para else { return Ok(()) };
        let mut v = if d.si(3) { vec![] } else { antes.clone() };
        let pos = d.texto(0);
        if !pos.trim().is_empty() {
            let p = numero(&pos).filter(|p| (0. ..=50.).contains(p)).ok_or("La posición va de 0 a 50 cm")? * CM;
            let k = d.elegido(1).min(3);
            let t = Tabulador { pos: p, tipo: [Alin::Izquierda, Alin::Centro, Alin::Derecha, Alin::Derecha][k], decimal: k == 3, lider: RELLENOS[d.elegido(2).min(3)].1 };
            v.retain(|x| (x.pos - p).abs() >= 0.5);
            v.push(t);
        } else if !d.si(3) {
            return Err("Escribe la posición de la tabulación".into());
        }
        self.editar_word(|e, s| e.tabuladores(s, &v));
        Ok(())
    }
}

/// Caption labels, as LibreOffice and Word offer them.
const ETIQUETAS: [&str; 4] = ["Ilustración", "Tabla", "Ecuación", "Dibujo"];

impl App {
    /// The caption dialog, or the table of figures one.
    pub(super) fn dialogo_leyenda(&mut self, indice: bool) {
        if let Err(e) = self.preparar_word() {
            return self.anotar(e);
        }
        let mut campos = vec![("Etiqueta", Valor::Elige(0, ETIQUETAS.iter().map(|s| s.to_string()).collect()))];
        if !indice {
            campos.push(("Texto", Valor::Texto(Campo::nuevo(""))));
        }
        let pestana = self.pestana_maq();
        let mut d = Dialogo::nuevo(if indice { "Índice de ilustraciones" } else { "Leyenda" }, Para::Leyenda(indice), campos, pestana);
        d.foco = if indice { 0 } else { 1 };
        self.abrir_dlg_maq(d);
    }

    pub(super) fn aceptar_leyenda(&mut self, d: &Dialogo, indice: bool) -> Result<(), String> {
        let etiqueta = crate::idioma::tr(ETIQUETAS[d.elegido(0).min(ETIQUETAS.len() - 1)]).to_string();
        if !indice {
            let texto = d.texto(1);
            self.editar_word(|e, s| e.insertar_leyenda(s, &etiqueta, &texto));
            return Ok(());
        }
        let titulo = crate::idioma::tr("Índice de ilustraciones").to_string();
        self.en_word(|v, f| {
            let mapa = v.paginas_de_parrafos();
            v.editar(f, |e, s| e.insertar_tabla_ilustraciones(s, &etiqueta, &titulo, &|p| mapa.get(&p).copied()))?;
            // With the table in, pages move: update it with the pages as they are now.
            let mapa = v.paginas_de_parrafos();
            let antes = v.editor().map(|e| e.contador_pasos());
            v.editar(f, |e, s| e.insertar_tabla_ilustraciones(s, &etiqueta, &titulo, &|p| mapa.get(&p).copied()))?;
            if let Some(e) = v.editor_mut().filter(|e| Some(e.contador_pasos()) != antes) {
                e.juntar_pasos();
            }
            Ok(())
        });
        Ok(())
    }
}
