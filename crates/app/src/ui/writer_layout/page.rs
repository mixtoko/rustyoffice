//! Page layout options of RustyWriter: the page dialog, columns and their line, page borders,
//! page colour, watermark, and odd and even headers.
use super::dialogo::{color_elegido, elige_color, Dialogo, Para, Valor, COLORES};
use super::*;
use documento::edicion::{CampoNuevo, DatosPagina, MarcaAgua, FORMATOS_NUMERO};
use documento::{Lado, TipoLado, Vertical};

const COLUMNAS: [&str; 3] = ["Una columna", "Dos columnas", "Tres columnas"];
/// Paper sizes offered in the page dialog; the last one is whatever was typed.
const PERSONALIZADO: &str = "Personalizado";
const VERTICAL: [&str; 3] = ["Arriba", "Centro", "Abajo"];
const ESTILOS_BORDE: [(&str, TipoLado); 4] = [("Continuo", TipoLado::Simple), ("Doble", TipoLado::Doble), ("Puntos", TipoLado::Puntos), ("Rayas", TipoLado::Rayas)];
const FUENTES_MARCA: [&str; 4] = ["Carlito", "Caladea", "Liberation Sans", "Liberation Serif"];

fn texto(s: String) -> Valor {
    Valor::Texto(Campo::nuevo(&s))
}
fn elige(i: usize, v: &[&str]) -> Valor {
    Valor::Elige(i, v.iter().map(|s| s.to_string()).collect())
}

impl App {
    /// Options added to the page menu of a document.
    pub(in crate::interfaz) fn opciones_pagina_maq(&self) -> Vec<barra::Opcion> {
        let Some(Vista::Word(v)) = self.vista() else { return vec![] };
        let n = v.seccion().map_or(1, |s| s.columnas);
        let linea = v.seccion().is_some_and(|s| s.linea_columnas);
        let mut o = vec![raya(), op("     Formato de página…", "", Accion::Maq(Am::FormatoPagina))];
        o.push(raya());
        o.extend(COLUMNAS.iter().enumerate().map(|(i, t)| op(format!("{}{t}", if n == i + 1 { "✓ " } else { "     " }), "", Accion::Maq(Am::Columnas(i as u8 + 1)))));
        if n > 1 {
            o.push(op(format!("{}{}", if linea { "✓ " } else { "     " }, crate::idioma::tr("Línea entre columnas")), "", Accion::Maq(Am::LineaColumnas)));
        }
        o.extend([
            raya(),
            op("     Bordes de página…", "", Accion::Maq(Am::BordesPagina)),
            op("     Color de página ▸", "", Accion::Maq(Am::MenuColorPagina)),
            op("     Marca de agua…", "", Accion::Maq(Am::MarcaAgua)),
            op("     Marca de agua con imagen…", "", Accion::Maq(Am::PictureWatermark)),
        ]);
        o
    }
    pub(super) fn orden_pagina_maq(&mut self, a: Am) {
        match a {
            Am::Columnas(n) => self.editar_word(|e, s| e.columnas_seccion(s, n)),
            Am::MenuColorPagina => {
                let actual = match self.vista() {
                    Some(Vista::Word(v)) => v.con_ed(|e| e.doc.fondo).flatten(),
                    _ => None,
                };
                let v = COLORES.iter().enumerate().filter(|c| c.1 .1 != Some(0x000000)).map(|(i, c)| op(format!("{}{}", if c.1 == actual { "✓ " } else { "     " }, c.0), "", Accion::Maq(Am::ColorPagina(i as u8)))).collect();
                self.abrir_menu(self.raton.0, self.raton.1, v);
            }
            Am::ColorPagina(i) => {
                let c = COLORES.get(i as usize).and_then(|c| c.1);
                self.editar_word(|e, s| e.color_pagina(s, c));
            }
            Am::LineaColumnas => {
                let si = matches!(self.vista(), Some(Vista::Word(v)) if v.seccion().is_some_and(|s| s.linea_columnas));
                self.editar_word(|e, s| e.linea_columnas(s, !si));
            }
            Am::ParesImpares => {
                let si = matches!(self.vista(), Some(Vista::Word(v)) if v.documento().is_some_and(|d| d.pares_impares));
                self.editar_en_fondo(|e, s| e.pares_impares(s, !si));
            }
            Am::PaginaDe => self.pagina_x_de_y(),
            Am::FormatoPagina => self.dialogo_pagina(),
            Am::BordesPagina => self.dialogo_bordes_pagina(),
            Am::MarcaAgua => self.dialogo_marca_agua(),
            _ => {}
        }
    }

    /// «Página 3 de 7» at the cursor, with live fields.
    fn pagina_x_de_y(&mut self) {
        if let Err(e) = self.preparar_word() {
            return self.anotar(e);
        }
        let (pagina, total) = match self.vista() {
            Some(Vista::Word(v)) => (v.pagina_actual() + 1, v.paginas.len()),
            _ => return,
        };
        let (a, b) = (crate::idioma::tr("Página "), crate::idioma::tr(" de "));
        self.editar_word(|e, s| {
            let s = e.escribir(s, a, &[])?;
            let s = e.insertar_campo(s, CampoNuevo::Pagina, pagina, total)?;
            let s = e.escribir(s, b, &[])?;
            let s = e.insertar_campo(s, CampoNuevo::Paginas, pagina, total)?;
            for _ in 0..3 {
                e.juntar_pasos();
            }
            Ok(s)
        });
    }

    fn seccion_actual(&mut self) -> Option<documento::Seccion> {
        if let Err(e) = self.preparar_word() {
            self.anotar(e);
            return None;
        }
        match self.vista() {
            Some(Vista::Word(v)) => v.seccion().cloned().map(|mut s| {
                s.bloques.clear();
                s
            }),
            _ => None,
        }
    }

    fn dialogo_pagina(&mut self) {
        use ooxml::papel::{papel, PAPELES};
        let Some(s) = self.seccion_actual() else { return };
        let d = DatosPagina::de(&s);
        let mut papeles: Vec<&str> = PAPELES.iter().map(|p| p.0).collect();
        papeles.push(PERSONALIZADO);
        let p = papel(d.ancho, d.alto).map_or(papeles.len() - 1, |i| i as usize);
        let fmt = FORMATOS_NUMERO.iter().position(|f| f.1 == d.num_formato).unwrap_or(0);
        let fmts: Vec<&str> = FORMATOS_NUMERO.iter().map(|f| f.0).collect();
        let vertical = match d.vertical {
            Vertical::Arriba => 0,
            Vertical::Centro => 1,
            Vertical::Abajo => 2,
        };
        let campos = vec![
            ("Papel", elige(p, &papeles)),
            ("Ancho (cm)", texto(cm(d.ancho))),
            ("Alto (cm)", texto(cm(d.alto))),
            ("Orientación", Valor::Elige((d.ancho > d.alto) as usize, vec![crate::idioma::trc("papel", "Vertical").to_string(), crate::idioma::trc("papel", "Horizontal").to_string()])),
            ("Margen superior (cm)", texto(cm(d.margen[0]))),
            ("Margen inferior (cm)", texto(cm(d.margen[2]))),
            ("Margen izquierdo (cm)", texto(cm(d.margen[3]))),
            ("Margen derecho (cm)", texto(cm(d.margen[1]))),
            ("Encabezado desde el borde (cm)", texto(cm(d.dist_cabecera))),
            ("Pie desde el borde (cm)", texto(cm(d.dist_pie))),
            ("Números de página", elige(fmt, &fmts)),
            ("Empezar en (vacío: seguir)", texto(d.num_inicial.map(|n| n.to_string()).unwrap_or_default())),
            ("Alineación vertical", elige(vertical, &VERTICAL)),
        ];
        let pestana = self.pestana_maq();
        self.abrir_dlg_maq(Dialogo::nuevo("Formato de página", Para::Pagina(Box::new(d)), campos, pestana));
    }

    fn dialogo_bordes_pagina(&mut self) {
        let Some(s) = self.seccion_actual() else { return };
        let l = s.bordes.iter().flatten().next().copied();
        let estilos: Vec<&str> = ESTILOS_BORDE.iter().map(|e| e.0).collect();
        let estilo = l.and_then(|l| ESTILOS_BORDE.iter().position(|e| e.1 == l.estilo)).unwrap_or(0);
        let campos = vec![
            ("Con borde", Valor::Si(l.is_some() || s.bordes.iter().all(Option::is_none))),
            ("Estilo", elige(estilo, &estilos)),
            ("Color", elige_color(Some(l.map_or(0, |l| l.color)))),
            ("Grosor (pt)", texto(format!("{}", l.map_or(0.75, |l| l.grosor)).replace('.', ","))),
            ("Distancia al texto (pt)", texto(format!("{}", l.map_or(12., |l| l.espacio).round()))),
        ];
        let pestana = self.pestana_maq();
        self.abrir_dlg_maq(Dialogo::nuevo("Bordes de página", Para::BordesPagina, campos, pestana));
    }

    fn dialogo_marca_agua(&mut self) {
        if let Err(e) = self.preparar_word() {
            return self.anotar(e);
        }
        let m = match self.vista() {
            Some(Vista::Word(v)) => v.editor().and_then(|e| e.marca_agua_actual()),
            _ => return,
        };
        let fuente = m.as_ref().and_then(|m| FUENTES_MARCA.iter().position(|f| *f == m.fuente)).unwrap_or(0);
        let campos = vec![
            ("Texto (vacío: sin marca)", texto(m.as_ref().map_or_else(|| crate::idioma::tr("BORRADOR").to_string(), |m| m.texto.clone()))),
            ("Fuente", elige(fuente, &FUENTES_MARCA)),
            ("Color", elige_color(Some(m.as_ref().map_or(0xC0C0C0, |m| m.color)))),
            ("Transparencia (%)", texto(format!("{}", ((1. - m.as_ref().map_or(0.5, |m| m.opacidad)) * 100.).round()))),
            ("Diagonal", Valor::Si(m.as_ref().is_none_or(|m| m.diagonal))),
        ];
        let pestana = self.pestana_maq();
        self.abrir_dlg_maq(Dialogo::nuevo("Marca de agua", Para::MarcaAgua, campos, pestana));
    }

    /// Accepts the page, borders or watermark dialog.
    pub(super) fn aceptar_pagina(&mut self, d: &Dialogo) -> Result<(), String> {
        let num = |i: usize, que: &str| numero(&d.texto(i)).ok_or(trf!("{}: escribe un número", crate::idioma::tr(que)));
        match &d.para {
            Para::Pagina(antes) => {
                use ooxml::papel::PAPELES;
                let mut p = (**antes).clone();
                let (w, h) = (num(1, "Ancho")? * CM, num(2, "Alto")? * CM);
                // A paper from the list wins unless the sizes were typed.
                let tecleado = (w - antes.ancho).abs() > 0.5 || (h - antes.alto).abs() > 0.5;
                (p.ancho, p.alto) = match PAPELES.get(d.elegido(0)) {
                    Some(x) if !tecleado => (x.1 as f32 / 20., x.2 as f32 / 20.),
                    _ => (w, h),
                };
                let apaisado = d.elegido(3) == 1;
                if (p.ancho > p.alto) != apaisado {
                    (p.ancho, p.alto) = (p.alto, p.ancho);
                }
                for (k, (i, que)) in [(4, "Margen superior"), (7, "Margen derecho"), (5, "Margen inferior"), (6, "Margen izquierdo")].into_iter().enumerate() {
                    p.margen[k] = num(i, que)? * CM;
                }
                p.dist_cabecera = num(8, "Encabezado")? * CM;
                p.dist_pie = num(9, "Pie")? * CM;
                p.num_formato = FORMATOS_NUMERO[d.elegido(10).min(FORMATOS_NUMERO.len() - 1)].1.to_string();
                p.num_inicial = match d.texto(11).trim() {
                    "" => None,
                    t => Some(t.parse::<i64>().ok().filter(|n| (0..=99_999).contains(n)).ok_or("El número de la primera página va de 0 a 99999")?),
                };
                p.vertical = [Vertical::Arriba, Vertical::Centro, Vertical::Abajo][d.elegido(12).min(2)];
                if p == **antes {
                    return Ok(());
                }
                if self.editar_en_fondo(|e, s| e.formato_pagina(s, &p)) {
                    Ok(())
                } else {
                    Err(self.nota_actual().unwrap_or_else(|| "No se pudo cambiar la página".into()))
                }
            }
            Para::BordesPagina => {
                let l = if d.si(0) {
                    let g = num(3, "Grosor")?;
                    if !(0.25..=12.).contains(&g) {
                        return Err("El grosor va de 0,25 a 12 puntos".into());
                    }
                    let e = num(4, "Distancia")?;
                    if !(0. ..=31.).contains(&e) {
                        return Err("La distancia va de 0 a 31 puntos".into());
                    }
                    let estilo = ESTILOS_BORDE[d.elegido(1).min(ESTILOS_BORDE.len() - 1)].1;
                    Some(Lado { grosor: g, color: color_elegido(&d.campos[2].1, Some(0)).unwrap_or(0), estilo, espacio: e })
                } else {
                    None
                };
                self.editar_en_fondo(|e, s| e.bordes_pagina(s, l));
                Ok(())
            }
            Para::MarcaAgua => {
                let t = d.texto(0).trim().to_string();
                let m = if t.is_empty() {
                    None
                } else {
                    let tr = num(3, "Transparencia")?;
                    if !(0. ..=100.).contains(&tr) {
                        return Err("La transparencia va de 0 a 100".into());
                    }
                    Some(MarcaAgua { texto: t, fuente: FUENTES_MARCA[d.elegido(1).min(FUENTES_MARCA.len() - 1)].into(), color: color_elegido(&d.campos[2].1, Some(0xC0C0C0)).unwrap_or(0xC0C0C0), opacidad: 1. - tr / 100., diagonal: d.si(4) })
                };
                self.editar_en_fondo(|e, s| e.marca_agua(s, m.as_ref()));
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn nota_actual(&self) -> Option<String> {
        self.pestanas.get(self.actual).and_then(|p| p.nota.clone())
    }
}
